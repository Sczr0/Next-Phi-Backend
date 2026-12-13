use std::{path::Path, time::Duration};

use sqlx::{
    AssertSqlSafe, ConnectOptions, Row, SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};

use crate::error::AppError;

use super::{PoolTuning, StatsStorage};

impl StatsStorage {
    /// 单库连接（兼容/测试）：统计池与领域池指向**同一文件**（历史行为）。
    pub async fn connect_sqlite(path: &str, wal: bool) -> Result<Self, AppError> {
        Self::connect_split(path, None, wal).await
    }

    /// D1（ADR-0002）双库连接：统计池 = `path`；领域池 = `state_path`
    /// （None 时指向同一文件——单文件兼容模式）。使用默认池调优参数。
    pub async fn connect_split(
        path: &str,
        state_path: Option<&str>,
        wal: bool,
    ) -> Result<Self, AppError> {
        Self::connect_split_tuned(path, state_path, wal, PoolTuning::default()).await
    }

    /// 同 `connect_split`，但由组合根显式注入连接池调优参数（D1/ADR-0002）。
    pub async fn connect_split_tuned(
        path: &str,
        state_path: Option<&str>,
        wal: bool,
        tuning: PoolTuning,
    ) -> Result<Self, AppError> {
        let effective_state_path = state_path.map(str::trim).filter(|s| !s.is_empty());
        let pool = Self::open_pool(
            path,
            wal,
            tuning.stats_max_connections.max(1),
            tuning.acquire_timeout_secs,
        )
        .await?;
        let state_pool = Self::open_pool(
            effective_state_path.unwrap_or(path),
            wal,
            tuning.state_max_connections.max(1),
            tuning.acquire_timeout_secs,
        )
        .await?;
        Ok(Self { pool, state_pool })
    }

    async fn open_pool(
        path: &str,
        wal: bool,
        max_connections: u32,
        acquire_timeout_secs: u64,
    ) -> Result<SqlitePool, AppError> {
        // 关键：通过 `SqliteConnectOptions` 的 pragma/factories 设置，确保池中每条连接
        // （含后台归档/清理、summary 读连接）都生效，避免旧实现里手动 PRAGMA
        // 只作用于首条连接而导致其它连接仍走默认 synchronous=FULL 的开销。
        let mut opt = SqliteConnectOptions::new()
            .filename(Path::new(path))
            .create_if_missing(true)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true)
            .synchronous(sqlx::sqlite::SqliteSynchronous::Normal)
            .log_statements(tracing::log::LevelFilter::Off)
            // D4: 新库直接使用增量自省（auto_vacuum=incremental），删除行后文件可回收；
            // 既有库需在首次 VACUUM（日常维护，见 StatsStorage::vacuum_and_optimize）后生效——
            // 增量模式无法单独从页面计数"重建"，必须配合一次 VACUUM 完成转换（SQLite 官方语义）。
            .pragma("auto_vacuum", "incremental");
        if wal {
            opt = opt.journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
        }
        // 显式限制池大小与获取超时（此前未设置 → 走 sqlx 默认 10 连接 / 30s acquire），
        // 与 busy_timeout=5s 协同，避免池饱和时请求长时间挂起。
        let pool = SqlitePoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(Duration::from_secs(acquire_timeout_secs.max(1)))
            .connect_with(opt)
            .await
            .map_err(|e| AppError::Internal(format!("sqlite connect: {e}")))?;
        Ok(pool)
    }

    pub async fn init_schema(&self) -> Result<(), AppError> {
        let stats_ddl = r"
        CREATE TABLE IF NOT EXISTS events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            ts_utc TEXT NOT NULL,
            route TEXT,
            feature TEXT,
            action TEXT,
            method TEXT,
            status INTEGER,
            duration_ms INTEGER,
            user_hash TEXT,
            client_ip_hash TEXT,
            instance TEXT,
            extra_json TEXT
        );
        -- 精简索引：从 13 个降至 4 个核心索引，提升写入性能
        -- 时间范围查询（预聚合/归档/热数据回退）
        CREATE INDEX IF NOT EXISTS idx_events_ts ON events(ts_utc);
        -- 按天聚合（每日预聚合任务）
        CREATE INDEX IF NOT EXISTS idx_events_day ON events(substr(ts_utc,1,10));
        -- 按功能+时间聚合（feature/route 查询）
        CREATE INDEX IF NOT EXISTS idx_events_ts_agg ON events(ts_utc, route, method, status)
            WHERE route IS NOT NULL;
        -- 按用户+时间（用户去重计数）
        CREATE INDEX IF NOT EXISTS idx_events_ts_user ON events(ts_utc, user_hash)
            WHERE user_hash IS NOT NULL;
        -- 按 IP+时间（IP 去重计数：DAU 回退路径 / summary unique_ips 的 COUNT(DISTINCT)
        -- 此前无索引支撑，回退到 events 时是最贵的单点查询）
        CREATE INDEX IF NOT EXISTS idx_events_ts_ip ON events(ts_utc, client_ip_hash)
            WHERE client_ip_hash IS NOT NULL;

        -- 按状态码聚合（http 请求维度），用于 summary status_codes 快速路径
        CREATE TABLE IF NOT EXISTS daily_status (
            date TEXT NOT NULL,
            status INTEGER NOT NULL,
            count INTEGER NOT NULL,
            PRIMARY KEY(date, status)
        );
        -- 按 instance 聚合（全量事件带 instance 的行），用于 summary instances 快速路径
        CREATE TABLE IF NOT EXISTS daily_instance (
            date TEXT NOT NULL,
            instance TEXT NOT NULL,
            count INTEGER NOT NULL,
            last_ts TEXT,
            PRIMARY KEY(date, instance)
        );
        -- 按 feature+action 聚合（业务打点维度），用于 summary actions 快速路径
        CREATE TABLE IF NOT EXISTS daily_action (
            date TEXT NOT NULL,
            feature TEXT NOT NULL,
            action TEXT NOT NULL,
            count INTEGER NOT NULL,
            last_ts TEXT,
            PRIMARY KEY(date, feature, action)
        );
        -- 按 user_hash+kind 聚合（每日去重），用于 summary unique_users / by_kind 快速路径
        CREATE TABLE IF NOT EXISTS daily_user (
            date TEXT NOT NULL,
            user_hash TEXT NOT NULL,
            kind TEXT,
            PRIMARY KEY(date, user_hash, kind)
        );
        -- summary unique_users 快速路径按 user_hash 去重计数；该索引让
        -- SELECT DISTINCT user_hash 走有序索引扫描（免 TEMP B-TREE 排序），
        -- 大区间（180 天）查询在低内存环境下差异可达数十秒。
        CREATE INDEX IF NOT EXISTS idx_daily_user_hash ON daily_user(user_hash);
        -- D2: 日期区间复合索引。summary 快路径的 DAU 查询是
        --   date BETWEEN ? AND ? + DISTINCT user_hash —— user-leading 索引覆盖不了
        --   日期区间过滤，日期拉大时退化为近似全表扫；按 date 前导的复合索引让
        --   区间过滤 + 去重都走索引（180 天区间是该查询的主要成本来源）。
        CREATE INDEX IF NOT EXISTS idx_daily_user_date ON daily_user(date, user_hash);
        -- 按 client_ip_hash 聚合（每日去重，仅 route NOT NULL 的 http 行），用于 summary unique_ips 快速路径
        CREATE TABLE IF NOT EXISTS daily_ip (
            date TEXT NOT NULL,
            ip_hash TEXT NOT NULL,
            PRIMARY KEY(date, ip_hash)
        );
        -- D2: 同 daily_user，unique_ips 的 date 区间 + DISTINCT 需要 date 前导索引。
        CREATE INDEX IF NOT EXISTS idx_daily_ip_date ON daily_ip(date, ip_hash);

        CREATE TABLE IF NOT EXISTS daily_agg (
            date TEXT NOT NULL,
            feature TEXT,
            route TEXT,
            method TEXT,
            count INTEGER NOT NULL,
            err_count INTEGER NOT NULL,
            PRIMARY KEY(date, feature, route, method)
        );

        -- DAU 预聚合表（每日批量写入，读时毫秒级）
        CREATE TABLE IF NOT EXISTS daily_dau (
            date TEXT PRIMARY KEY,
            active_users INTEGER NOT NULL DEFAULT 0,
            active_ips INTEGER NOT NULL DEFAULT 0
        );

        -- 延迟统计预聚合表
        CREATE TABLE IF NOT EXISTS daily_latency (
            date TEXT NOT NULL,
            feature TEXT,
            route TEXT,
            method TEXT,
            sample_count INTEGER NOT NULL,
            min_ms INTEGER,
            avg_ms REAL,
            max_ms INTEGER,
            PRIMARY KEY(date, feature, route, method)
        );
        -- 记录已聚合的 UTC 日（用于 summary 快速路径检测 daily_agg 是否覆盖某段范围）
        CREATE INDEX IF NOT EXISTS idx_daily_agg_date ON daily_agg(date);
        -- summary 快速路径只会在「预聚合已补齐」的前提下开启，避免误取部分天 preagg 返回缺失
        CREATE TABLE IF NOT EXISTS stats_meta (
            key TEXT PRIMARY KEY,
            value TEXT
        );
        ";
        sqlx::query(stats_ddl)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("init stats schema: {e}")))?;

        // D1（ADR-0002）：领域库 DDL（8 张业务表）——在领域池执行
        //（单文件兼容模式下与 stats 池同一文件，双库模式写入 state.db）。
        let state_ddl = r"

        -- Leaderboard tables (no images, textual details only)
        CREATE TABLE IF NOT EXISTS leaderboard_rks (
            user_hash TEXT PRIMARY KEY,
            total_rks REAL NOT NULL,
            user_kind TEXT,
            suspicion_score REAL NOT NULL DEFAULT 0.0,
            is_hidden INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_lb_rks_order ON leaderboard_rks(total_rks DESC, updated_at ASC, user_hash ASC);
        CREATE INDEX IF NOT EXISTS idx_lb_visible_order ON leaderboard_rks(is_hidden, total_rks DESC, updated_at ASC, user_hash ASC);
        CREATE INDEX IF NOT EXISTS idx_lb_suspicion_order ON leaderboard_rks(suspicion_score DESC, total_rks DESC, user_hash ASC);

        CREATE TABLE IF NOT EXISTS user_profile (
            user_hash TEXT PRIMARY KEY,
            alias TEXT UNIQUE COLLATE NOCASE,
            is_public INTEGER NOT NULL DEFAULT 0,
            show_rks_composition INTEGER NOT NULL DEFAULT 1,
            show_best_top3 INTEGER NOT NULL DEFAULT 1,
            show_ap_top3 INTEGER NOT NULL DEFAULT 1,
            user_kind TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_profile_public ON user_profile(is_public);

        CREATE TABLE IF NOT EXISTS save_submissions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_hash TEXT NOT NULL,
            total_rks REAL NOT NULL,
            acc_stats TEXT,
            rks_jump REAL,
            route TEXT,
            client_ip_hash TEXT,
            details_json TEXT,
            suspicion_score REAL NOT NULL DEFAULT 0.0,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_submissions_user ON save_submissions(user_hash, created_at DESC);
        CREATE INDEX IF NOT EXISTS idx_submissions_user_created_id ON save_submissions(user_hash, created_at DESC, id DESC);
        CREATE INDEX IF NOT EXISTS idx_submissions_user_total_rks ON save_submissions(user_hash, total_rks DESC);

        CREATE TABLE IF NOT EXISTS leaderboard_details (
            user_hash TEXT PRIMARY KEY,
            rks_composition_json TEXT,
            best_top3_json TEXT,
            ap_top3_json TEXT,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS session_token_blacklist (
            jti TEXT PRIMARY KEY,
            expires_at TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_session_blacklist_expires_at ON session_token_blacklist(expires_at);

        CREATE TABLE IF NOT EXISTS session_logout_gate (
            user_hash TEXT PRIMARY KEY,
            logout_before TEXT NOT NULL,
            expires_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_session_logout_gate_expires_at ON session_logout_gate(expires_at);

        CREATE TABLE IF NOT EXISTS user_moderation_state (
            user_hash TEXT PRIMARY KEY,
            status TEXT NOT NULL DEFAULT 'active',
            reason TEXT,
            updated_by TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            expires_at TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_user_moderation_status ON user_moderation_state(status, updated_at DESC);
        CREATE INDEX IF NOT EXISTS idx_user_moderation_status_nocase ON user_moderation_state(status COLLATE NOCASE, updated_at DESC);

        CREATE TABLE IF NOT EXISTS moderation_flags (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_hash TEXT NOT NULL,
            status TEXT NOT NULL,
            reason TEXT,
            severity INTEGER NOT NULL DEFAULT 0,
            created_by TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_moderation_flags_user_created ON moderation_flags(user_hash, created_at DESC);
        ";
        sqlx::query(state_ddl)
            .execute(&self.state_pool)
            .await
            .map_err(|e| AppError::Internal(format!("init state schema: {e}")))?;
        // `daily_agg` 在 fast-path 中需要按 feature/route/max(ts_utc) 输出 last_ts，
        // 而初始建表不含该列，需幂等补一次。
        self.ensure_daily_agg_last_ts_column().await?;

        // 清理历史遗留索引：早期版本曾在 events 上创建 13 个冗余索引，索引精简
        // 重构后旧库不会自动删除。残留索引会误导 SQLite 优化器选择次优计划（例如
        // summary 今日热数据查询被 covering 索引诱导向全表扫描历史业务事件，而非
        // 仅扫当天范围，实测慢 50~100 倍）。DROP INDEX IF EXISTS 幂等安全。
        for legacy in [
            "idx_events_feature_ts",
            "idx_events_route_ts",
            "idx_events_ts_user_hash",
            "idx_events_ts_client_ip_hash",
            "idx_events_http_agg",
            "idx_events_feature_action_ts",
            "idx_events_instance_ts",
            "idx_events_latency_route_duration_ts",
            "idx_events_ts_feature",
            "idx_events_feature_ts_user",
            "idx_events_http_ip_ts",
            "idx_events_ts_instance",
            "idx_events_latency_ts_route_method_feature_duration",
        ] {
            sqlx::query(AssertSqlSafe(format!("DROP INDEX IF EXISTS {legacy}")))
                .execute(&self.pool)
                .await
                .map_err(|e| AppError::Internal(format!("drop legacy index {legacy}: {e}")))?;
        }
        Ok(())
    }

    /// 读取 stats_meta 键值。不带缺失 key 返回 None。
    pub async fn get_stats_meta(&self, key: &str) -> Result<Option<String>, AppError> {
        let row = sqlx::query("SELECT value FROM stats_meta WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("read stats_meta {key}: {e}")))?;
        match row {
            Some(r) => r
                .try_get::<String, _>("value")
                .map(Some)
                .map_err(|e| AppError::Internal(format!("decode stats_meta {key}: {e}"))),
            None => Ok(None),
        }
    }

    /// 写入 stats_meta 键值。
    pub async fn set_stats_meta(&self, key: &str, value: &str) -> Result<(), AppError> {
        sqlx::query(
            "INSERT INTO stats_meta (key, value) VALUES (?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(format!("write stats_meta {key}: {e}")))?;
        Ok(())
    }

    /// 判断当前是否为双库模式（`pool` 与 `state_pool` 的 `main` 数据库文件路径不同）。
    pub async fn is_split_db(&self) -> Result<bool, AppError> {
        let stats_file: Option<String> =
            sqlx::query_scalar("SELECT file FROM pragma_database_list WHERE name = 'main'")
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| AppError::Internal(format!("query stats db file: {e}")))?;
        let state_file: Option<String> =
            sqlx::query_scalar("SELECT file FROM pragma_database_list WHERE name = 'main'")
                .fetch_optional(&self.state_pool)
                .await
                .map_err(|e| AppError::Internal(format!("query state db file: {e}")))?;
        Ok(matches!(
            (stats_file.as_deref(), state_file.as_deref()),
            (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() && a != b
        ))
    }

    /// 日常数据库维护（D4/D7）：VACUUM 回收删除行占用的页面 + PRAGMA optimize 刷新查询计划。
    ///
    /// 注意：
    /// - `VACUUM` 不可在事务内执行，且会短暂抢占数据库写锁——由每日凌晨维护任务
    ///   （低峰）调用，`busy_timeout=5s` 兜底；
    /// - 对既有库而言，连接级 `auto_vacuum=incremental`（见 connect_sqlite）仅写入
    ///   头部标记，**首次 VACUUM 才完成模式转换**——本方法即该转换发生点；
    /// - 高频调用无意义：无删除时 VACUUM 只是空转重建，因此固定在每日聚合任务后。
    pub async fn vacuum_and_optimize(&self) -> Result<(), AppError> {
        sqlx::query("VACUUM;")
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("vacuum: {e}")))?;
        sqlx::query("PRAGMA optimize;")
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("pragma optimize: {e}")))?;
        if self.is_split_db().await? {
            sqlx::query("VACUUM;")
                .execute(&self.state_pool)
                .await
                .map_err(|e| AppError::Internal(format!("state vacuum: {e}")))?;
            sqlx::query("PRAGMA optimize;")
                .execute(&self.state_pool)
                .await
                .map_err(|e| AppError::Internal(format!("state pragma optimize: {e}")))?;
        }
        Ok(())
    }

    /// 为历史上未包含 `last_ts` 列的 `daily_agg` 表幂等补列；已存在时跳过。
    async fn ensure_daily_agg_last_ts_column(&self) -> Result<(), AppError> {
        let rows = sqlx::query("PRAGMA table_info(daily_agg)")
            .fetch_all(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("table_info daily_agg: {e}")))?;
        let mut has_last_ts = false;
        for r in rows {
            if let Ok(name) = r.try_get::<String, _>("name")
                && name == "last_ts"
            {
                has_last_ts = true;
                break;
            }
        }
        if !has_last_ts {
            sqlx::query("ALTER TABLE daily_agg ADD COLUMN last_ts TEXT")
                .execute(&self.pool)
                .await
                .map_err(|e| AppError::Internal(format!("alter daily_agg last_ts: {e}")))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db_path(prefix: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "phi_stats_conn_test_{}_{}.db",
            prefix,
            uuid::Uuid::new_v4()
        ))
    }

    async fn build_storage(path: &std::path::Path) -> StatsStorage {
        let storage = StatsStorage::connect_sqlite(path.to_string_lossy().as_ref(), false)
            .await
            .expect("connect sqlite");
        storage.init_schema().await.expect("init schema");
        storage
    }

    /// D7: 维护方法在有删除行的库上必须可执行（VACUUM 在临时库上完成 auto_vacuum 转换，
    /// 且不产生错误）；同时验证 D2 复合索引已创建。
    #[tokio::test]
    async fn vacuum_and_optimize_runs_on_temp_db() {
        let path = temp_db_path("vacuum_optimize");
        let storage = build_storage(&path).await;

        // 造一行、删一行，制造可回收页面。
        sqlx::query(
            "INSERT INTO daily_user (date, user_hash, kind) VALUES ('2026-01-01', 'u1', 'save')",
        )
        .execute(&storage.pool)
        .await
        .expect("insert");
        sqlx::query("DELETE FROM daily_user WHERE date = '2026-01-01'")
            .execute(&storage.pool)
            .await
            .expect("delete");

        storage.vacuum_and_optimize().await.expect("vacuum ok");

        // D2 索引应已随 init_schema 创建。
        let idx: i64 = sqlx::query_scalar(
            "SELECT COUNT(1) FROM sqlite_master WHERE type = 'index' AND name IN ('idx_daily_user_date', 'idx_daily_ip_date')",
        )
        .fetch_one(&storage.pool)
        .await
        .expect("query index");
        assert_eq!(idx, 2, "D2 复合索引应存在");

        let _ = std::fs::remove_file(&path);
    }

    /// D1/ADR-0002：`connect_split_tuned` 应把显式池参数（max_connections）落到两个池。
    #[tokio::test]
    async fn connect_split_tuned_applies_pool_limits() {
        let path = temp_db_path("pool_tuning");
        let storage = StatsStorage::connect_split_tuned(
            path.to_string_lossy().as_ref(),
            None,
            false,
            PoolTuning {
                stats_max_connections: 3,
                state_max_connections: 2,
                acquire_timeout_secs: 7,
            },
        )
        .await
        .expect("connect tuned");

        assert_eq!(storage.pool.options().get_max_connections(), 3);
        assert_eq!(storage.state_pool.options().get_max_connections(), 2);

        let _ = std::fs::remove_file(&path);
    }

    /// D1（ADR-0002）：双库模式下统计表/领域表各自落位、互斥。
    #[tokio::test]
    async fn connect_split_places_tables_in_their_files() {
        let stats_path = temp_db_path("split_stats");
        let state_path = temp_db_path("split_state");
        let storage = StatsStorage::connect_split(
            stats_path.to_string_lossy().as_ref(),
            Some(state_path.to_string_lossy().as_ref()),
            false,
        )
        .await
        .expect("split connect");
        storage.init_schema().await.expect("schema");

        // 统计文件应含统计表、不含领域表
        let stats_tables: i64 = sqlx::query_scalar(
            "SELECT COUNT(1) FROM sqlite_master WHERE type='table' AND name IN ('events','daily_agg','stats_meta')",
        )
        .fetch_one(&storage.pool)
        .await
        .expect("stats tables");
        assert_eq!(stats_tables, 3, "统计文件应含事件/聚合/元表");
        let domain_in_stats: i64 = sqlx::query_scalar(
            "SELECT COUNT(1) FROM sqlite_master WHERE type='table' AND name IN ('leaderboard_rks','save_submissions','session_token_blacklist')",
        )
        .fetch_one(&storage.pool)
        .await
        .expect("domain-in-stats");
        assert_eq!(domain_in_stats, 0, "统计文件不得含领域表（互斥）");

        // 领域文件应含领域表、不含统计表
        let domain_tables: i64 = sqlx::query_scalar(
            "SELECT COUNT(1) FROM sqlite_master WHERE type='table' AND name IN ('leaderboard_rks','save_submissions','session_token_blacklist','moderation_flags')",
        )
        .fetch_one(&storage.state_pool)
        .await
        .expect("domain tables");
        assert_eq!(domain_tables, 4, "领域文件应含业务表");
        let stats_in_state: i64 = sqlx::query_scalar(
            "SELECT COUNT(1) FROM sqlite_master WHERE type='table' AND name IN ('events','daily_agg','stats_meta')",
        )
        .fetch_one(&storage.state_pool)
        .await
        .expect("stats-in-state");
        assert_eq!(stats_in_state, 0, "领域文件不得含统计表（互斥）");

        let _ = std::fs::remove_file(&stats_path);
        let _ = std::fs::remove_file(&state_path);
    }

    #[tokio::test]
    async fn empty_state_db_path_falls_back_to_single_file_mode() {
        for empty in [Some(""), Some("   ")] {
            let path = temp_db_path("empty_state");
            let storage =
                StatsStorage::connect_split(path.to_string_lossy().as_ref(), empty, false)
                    .await
                    .expect("connect");
            assert!(
                !storage.is_split_db().await.expect("is_split"),
                "空 state_db_path 应回退为单文件模式"
            );
            storage.init_schema().await.expect("schema");
            storage
                .set_user_moderation_status(
                    "u1",
                    "banned",
                    Some("test"),
                    "admin:test",
                    "2026-01-01T00:00:00Z",
                )
                .await
                .expect("moderation status works");
            let _ = std::fs::remove_file(&path);
        }
    }

    #[tokio::test]
    async fn split_db_moderation_alias_and_vacuum_hit_state_pool() {
        let stats_path = temp_db_path("split_ops_stats");
        let state_path = temp_db_path("split_ops_state");
        let storage = StatsStorage::connect_split(
            stats_path.to_string_lossy().as_ref(),
            Some(state_path.to_string_lossy().as_ref()),
            false,
        )
        .await
        .expect("split connect");
        assert!(storage.is_split_db().await.expect("is_split"));
        storage.init_schema().await.expect("schema");

        storage
            .set_user_moderation_status(
                "u1",
                "banned",
                Some("cheating"),
                "admin:abc",
                "2026-01-01T00:00:00Z",
            )
            .await
            .expect("moderation status on state_pool");
        assert_eq!(
            storage
                .get_user_moderation_status("u1")
                .await
                .expect("read status")
                .as_deref(),
            Some("banned")
        );

        storage
            .force_set_user_alias("u1", "Alice", "2026-01-01T00:00:00Z")
            .await
            .expect("force alias on state_pool");

        storage
            .vacuum_and_optimize()
            .await
            .expect("vacuum both pools");

        let _ = std::fs::remove_file(&stats_path);
        let _ = std::fs::remove_file(&state_path);
    }
}
