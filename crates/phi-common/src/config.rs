use config::{Config as ConfigBuilder, ConfigError, Environment, File};
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// 全局配置单例
static CONFIG: OnceCell<AppConfig> = OnceCell::new();

/// 服务器配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    /// 监听地址
    pub host: String,
    /// 监听端口
    pub port: u16,
}

/// CDN 鉴权模式
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "PascalCase")]
pub enum CdnAuthMode {
    TypeA,
    TypeB,
    TypeC,
    #[default]
    TypeD,
}

/// 曲绘签名URL配置（CDN防盗链）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IllustrationSigningConfig {
    /// 是否启用签名URL
    #[serde(default)]
    pub enabled: bool,
    /// 鉴权模式：TypeA / TypeB / TypeC / TypeD
    #[serde(default)]
    pub mode: CdnAuthMode,
    /// 主鉴权密钥（建议通过 APP_RESOURCES_ILLUSTRATION_SIGNING_KEY 环境变量覆盖）
    #[serde(default)]
    pub key: String,
    /// 备鉴权密钥（密钥轮换时使用，校验时主密钥优先，备密钥兜底）
    #[serde(default)]
    pub backup_key: Option<String>,
    /// 有效期（秒），与CDN侧保持一致
    #[serde(default = "IllustrationSigningConfig::default_ttl_secs")]
    pub ttl_secs: u64,
    /// 鉴权加密串参数名称（TypeA/TypeD 使用，默认 "token"）
    #[serde(default = "IllustrationSigningConfig::default_token_param")]
    pub token_param: String,
    /// 时间戳参数名称（TypeD 使用，默认 "t"）
    #[serde(default = "IllustrationSigningConfig::default_timestamp_param")]
    pub timestamp_param: String,
}

impl IllustrationSigningConfig {
    const fn default_ttl_secs() -> u64 {
        300
    }
    fn default_token_param() -> String {
        "token".to_string()
    }
    fn default_timestamp_param() -> String {
        "t".to_string()
    }
}

impl Default for IllustrationSigningConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: CdnAuthMode::default(),
            key: String::new(),
            backup_key: None,
            ttl_secs: Self::default_ttl_secs(),
            token_param: Self::default_token_param(),
            timestamp_param: Self::default_timestamp_param(),
        }
    }
}

/// 资源配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourcesConfig {
    /// 资源基础路径
    pub base_path: String,
    /// 曲绘仓库 URL
    pub illustration_repo: String,
    /// 曲绘文件夹名
    pub illustration_folder: String,
    /// 曲绘外部资源基地址（HTTP），用于不依赖 Git/本地仓库时按需回源（例如 https://somnia.xtower.site）
    #[serde(default)]
    pub illustration_external_base_url: Option<String>,
    /// 曲绘外链目录模式：`legacy`（illustration/illustrationLowRes）或 `lilith`（ill/illLow）
    #[serde(default = "ResourcesConfig::default_external_illustration_dir_mode")]
    pub external_illustration_dir_mode: String,
    /// 曲绘外链文件后缀：`png` / `webp` / `avif` / `jpg` / `jpeg`
    #[serde(default = "ResourcesConfig::default_external_illustration_ext")]
    pub external_illustration_ext: String,
    /// 启动时是否自动同步曲绘仓库（默认关闭，避免启动强依赖外部网络/Git）
    #[serde(default = "ResourcesConfig::default_illustration_repo_auto_sync")]
    pub illustration_repo_auto_sync: bool,
    /// info 数据目录（包含 difficulty.csv）
    pub info_path: String,
    /// info 文件远程基地址（如 `https://example.com/info`），留空则仅使用本地文件
    #[serde(default)]
    pub info_base_url: Option<String>,
    /// 曲绘签名URL配置（CDN防盗链），None 表示不启用
    #[serde(default)]
    pub illustration_signing: Option<IllustrationSigningConfig>,
}

impl ResourcesConfig {
    const fn default_illustration_repo_auto_sync() -> bool {
        false
    }

    fn default_external_illustration_dir_mode() -> String {
        "legacy".to_string()
    }

    fn default_external_illustration_ext() -> String {
        "png".to_string()
    }
}

/// 日志配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingConfig {
    /// 日志级别
    pub level: String,
    /// 日志格式
    pub format: String,
}

/// API 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiConfig {
    /// API 路由前缀
    pub prefix: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfig {
    #[serde(default = "SessionConfig::default_enabled")]
    pub enabled: bool,
    #[serde(default = "SessionConfig::default_jwt_issuer")]
    pub jwt_issuer: String,
    #[serde(default = "SessionConfig::default_jwt_audience")]
    pub jwt_audience: String,
    #[serde(default = "SessionConfig::default_jwt_secret")]
    pub jwt_secret: String,
    #[serde(default = "SessionConfig::default_access_ttl_secs")]
    pub access_ttl_secs: u64,
    #[serde(default = "SessionConfig::default_revoke_all_grace_secs")]
    pub revoke_all_grace_secs: u64,
    #[serde(default = "SessionConfig::default_revoke_ttl_secs")]
    pub revoke_ttl_secs: u64,
    #[serde(default = "SessionConfig::default_exchange_shared_secret")]
    pub exchange_shared_secret: String,
}
impl SessionConfig {
    const fn default_enabled() -> bool {
        true
    }
    fn default_jwt_issuer() -> String {
        "phi-backend".to_string()
    }
    fn default_jwt_audience() -> String {
        "phi-clients".to_string()
    }
    fn default_jwt_secret() -> String {
        std::env::var("APP_SESSION_JWT_SECRET").unwrap_or_default()
    }
    const fn default_access_ttl_secs() -> u64 {
        900
    }
    const fn default_revoke_all_grace_secs() -> u64 {
        10
    }
    const fn default_revoke_ttl_secs() -> u64 {
        864_000
    }
    fn default_exchange_shared_secret() -> String {
        std::env::var("APP_SESSION_EXCHANGE_SHARED_SECRET").unwrap_or_default()
    }
}
impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            enabled: Self::default_enabled(),
            jwt_issuer: Self::default_jwt_issuer(),
            jwt_audience: Self::default_jwt_audience(),
            jwt_secret: Self::default_jwt_secret(),
            access_ttl_secs: Self::default_access_ttl_secs(),
            revoke_all_grace_secs: Self::default_revoke_all_grace_secs(),
            revoke_ttl_secs: Self::default_revoke_ttl_secs(),
            exchange_shared_secret: Self::default_exchange_shared_secret(),
        }
    }
}
/// 开放平台 GitHub OAuth 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenPlatformGithubConfig {
    /// GitHub OAuth client_id
    #[serde(default = "OpenPlatformGithubConfig::default_client_id")]
    pub client_id: String,
    /// GitHub OAuth client_secret
    #[serde(default = "OpenPlatformGithubConfig::default_client_secret")]
    pub client_secret: String,
    /// GitHub OAuth 回调地址
    #[serde(default = "OpenPlatformGithubConfig::default_redirect_uri")]
    pub redirect_uri: String,
    /// OAuth scope
    #[serde(default = "OpenPlatformGithubConfig::default_scope")]
    pub scope: String,
    /// GitHub OAuth 授权地址
    #[serde(default = "OpenPlatformGithubConfig::default_authorize_url")]
    pub authorize_url: String,
    /// GitHub OAuth token 交换地址
    #[serde(default = "OpenPlatformGithubConfig::default_token_url")]
    pub token_url: String,
    /// GitHub API 基地址
    #[serde(default = "OpenPlatformGithubConfig::default_api_base_url")]
    pub api_base_url: String,
    /// 登录成功后跳转地址（控制台）
    #[serde(default = "OpenPlatformGithubConfig::default_post_login_redirect")]
    pub post_login_redirect: String,
    /// OAuth state 有效期（秒）
    #[serde(default = "OpenPlatformGithubConfig::default_state_ttl_secs")]
    pub state_ttl_secs: u64,
    /// OAuth HTTP 超时（秒）
    #[serde(default = "OpenPlatformGithubConfig::default_http_timeout_secs")]
    pub http_timeout_secs: u64,
    /// OAuth HTTP 重试次数（仅网络波动时）
    #[serde(default = "OpenPlatformGithubConfig::default_http_retry_count")]
    pub http_retry_count: u32,
}

impl OpenPlatformGithubConfig {
    fn default_client_id() -> String {
        std::env::var("APP_OPEN_PLATFORM_GITHUB_CLIENT_ID").unwrap_or_default()
    }
    fn default_client_secret() -> String {
        std::env::var("APP_OPEN_PLATFORM_GITHUB_CLIENT_SECRET").unwrap_or_default()
    }
    fn default_redirect_uri() -> String {
        std::env::var("APP_OPEN_PLATFORM_GITHUB_REDIRECT_URI")
            .unwrap_or_else(|_| "http://localhost:3939/api/v2/auth/github/callback".into())
    }
    fn default_scope() -> String {
        "read:user user:email".to_string()
    }
    fn default_authorize_url() -> String {
        "https://github.com/login/oauth/authorize".to_string()
    }
    fn default_token_url() -> String {
        "https://github.com/login/oauth/access_token".to_string()
    }
    fn default_api_base_url() -> String {
        "https://api.github.com".to_string()
    }
    fn default_post_login_redirect() -> String {
        "/open-platform".to_string()
    }
    const fn default_state_ttl_secs() -> u64 {
        600
    }
    const fn default_http_timeout_secs() -> u64 {
        10
    }
    const fn default_http_retry_count() -> u32 {
        2
    }
}

impl Default for OpenPlatformGithubConfig {
    fn default() -> Self {
        Self {
            client_id: Self::default_client_id(),
            client_secret: Self::default_client_secret(),
            redirect_uri: Self::default_redirect_uri(),
            scope: Self::default_scope(),
            authorize_url: Self::default_authorize_url(),
            token_url: Self::default_token_url(),
            api_base_url: Self::default_api_base_url(),
            post_login_redirect: Self::default_post_login_redirect(),
            state_ttl_secs: Self::default_state_ttl_secs(),
            http_timeout_secs: Self::default_http_timeout_secs(),
            http_retry_count: Self::default_http_retry_count(),
        }
    }
}

/// 开放平台开发者会话配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenPlatformSessionConfig {
    /// 开发者会话 JWT 发行方
    #[serde(default = "OpenPlatformSessionConfig::default_jwt_issuer")]
    pub jwt_issuer: String,
    /// 开发者会话 JWT 受众
    #[serde(default = "OpenPlatformSessionConfig::default_jwt_audience")]
    pub jwt_audience: String,
    /// 开发者会话 JWT 密钥
    #[serde(default = "OpenPlatformSessionConfig::default_jwt_secret")]
    pub jwt_secret: String,
    /// 会话有效期（秒）
    #[serde(default = "OpenPlatformSessionConfig::default_ttl_secs")]
    pub ttl_secs: u64,
    /// 会话 cookie 名称
    #[serde(default = "OpenPlatformSessionConfig::default_cookie_name")]
    pub cookie_name: String,
    /// 会话 cookie 是否强制 Secure
    #[serde(default = "OpenPlatformSessionConfig::default_cookie_secure")]
    pub cookie_secure: bool,
}

impl OpenPlatformSessionConfig {
    fn default_jwt_issuer() -> String {
        "phi-open-platform".to_string()
    }
    fn default_jwt_audience() -> String {
        "phi-open-platform-console".to_string()
    }
    fn default_jwt_secret() -> String {
        std::env::var("APP_OPEN_PLATFORM_SESSION_JWT_SECRET").unwrap_or_default()
    }
    const fn default_ttl_secs() -> u64 {
        86_400
    }
    fn default_cookie_name() -> String {
        "op_session".to_string()
    }
    const fn default_cookie_secure() -> bool {
        false
    }
}

impl Default for OpenPlatformSessionConfig {
    fn default() -> Self {
        Self {
            jwt_issuer: Self::default_jwt_issuer(),
            jwt_audience: Self::default_jwt_audience(),
            jwt_secret: Self::default_jwt_secret(),
            ttl_secs: Self::default_ttl_secs(),
            cookie_name: Self::default_cookie_name(),
            cookie_secure: Self::default_cookie_secure(),
        }
    }
}

/// 开放平台 API Key 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenPlatformApiKeyConfig {
    /// live key 前缀
    #[serde(default = "OpenPlatformApiKeyConfig::default_live_prefix")]
    pub live_prefix: String,
    /// test key 前缀
    #[serde(default = "OpenPlatformApiKeyConfig::default_test_prefix")]
    pub test_prefix: String,
    /// key hash 使用的服务端密钥（建议通过环境变量注入）
    #[serde(default = "OpenPlatformApiKeyConfig::default_hash_secret")]
    pub hash_secret: String,
    /// key 随机体字节数（越大越难猜）
    #[serde(default = "OpenPlatformApiKeyConfig::default_random_bytes")]
    pub random_bytes: usize,
    /// 轮换默认过渡窗口（秒），0 表示立即失效旧 key
    #[serde(default = "OpenPlatformApiKeyConfig::default_rotate_grace_secs")]
    pub rotate_grace_secs: u64,
    /// 默认 scopes
    #[serde(default = "OpenPlatformApiKeyConfig::default_scopes")]
    pub default_scopes: Vec<String>,
    /// 每分钟限流阈值（按 key_id + client_ip）
    #[serde(default = "OpenPlatformApiKeyConfig::default_rate_limit_per_minute")]
    pub rate_limit_per_minute: u32,
}

impl OpenPlatformApiKeyConfig {
    fn default_live_prefix() -> String {
        "pgr_live_".to_string()
    }
    fn default_test_prefix() -> String {
        "pgr_test_".to_string()
    }
    fn default_hash_secret() -> String {
        std::env::var("APP_OPEN_PLATFORM_API_KEY_HASH_SECRET").unwrap_or_default()
    }
    const fn default_random_bytes() -> usize {
        24
    }
    const fn default_rotate_grace_secs() -> u64 {
        86_400
    }
    fn default_scopes() -> Vec<String> {
        vec!["public.read".to_string()]
    }
    const fn default_rate_limit_per_minute() -> u32 {
        120
    }
}

impl Default for OpenPlatformApiKeyConfig {
    fn default() -> Self {
        Self {
            live_prefix: Self::default_live_prefix(),
            test_prefix: Self::default_test_prefix(),
            hash_secret: Self::default_hash_secret(),
            random_bytes: Self::default_random_bytes(),
            rotate_grace_secs: Self::default_rotate_grace_secs(),
            default_scopes: Self::default_scopes(),
            rate_limit_per_minute: Self::default_rate_limit_per_minute(),
        }
    }
}

/// 委托授权配置（单 client 的简化 OAuth2）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DelegationConfig {
    /// 是否启用委托授权
    pub enabled: bool,
    /// 委托库 SQLite 路径
    pub sqlite_path: String,
    /// 委托库是否启用 WAL
    pub sqlite_wal: bool,
    /// 唯一 client_id
    pub client_id: String,
    /// client_secret（建议通过 APP_DELEGATION_CLIENT_SECRET 覆盖）
    pub client_secret: String,
    /// 唯一注册的 redirect_uri
    pub redirect_uri: String,
    /// lilith 同意页地址
    pub consent_url: String,
    /// 允许的 scope
    pub scopes: Vec<String>,
    /// access token 有效期（秒）
    pub access_ttl_secs: u64,
    /// refresh token 有效期（秒）
    pub refresh_ttl_secs: u64,
    /// 委托总有效期（秒）
    pub delegation_ttl_secs: u64,
    /// LeanCloud 凭证加密密钥（64 hex = 32 bytes）
    pub credential_key: String,
    /// 凭证加密密钥版本
    pub credential_key_version: u32,
}

impl Default for DelegationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            sqlite_path: "./resources/delegation.db".to_string(),
            sqlite_wal: true,
            client_id: "re0auth".to_string(),
            client_secret: std::env::var("APP_DELEGATION_CLIENT_SECRET").unwrap_or_default(),
            redirect_uri: "https://re0auth.r0semi.net/api/me/bindings/callback".to_string(),
            consent_url: "https://lilith.xtower.site/delegations/consent".to_string(),
            scopes: vec![
                "phigros.query.save.read".to_string(),
                "phigros.query.rks.read".to_string(),
            ],
            access_ttl_secs: 300,
            refresh_ttl_secs: 2_592_000,
            delegation_ttl_secs: 7_776_000,
            credential_key: std::env::var("APP_DELEGATION_CREDENTIAL_KEY").unwrap_or_default(),
            credential_key_version: 1,
        }
    }
}

/// 开放平台配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenPlatformConfig {
    /// 是否启用开放平台
    #[serde(default = "OpenPlatformConfig::default_enabled")]
    pub enabled: bool,
    /// 开放平台 SQLite 路径
    #[serde(default = "OpenPlatformConfig::default_sqlite_path")]
    pub sqlite_path: String,
    /// 开放平台 SQLite 是否启用 WAL
    #[serde(default = "OpenPlatformConfig::default_sqlite_wal")]
    pub sqlite_wal: bool,
    /// GitHub OAuth 配置
    #[serde(default)]
    pub github: OpenPlatformGithubConfig,
    /// 开发者会话配置
    #[serde(default)]
    pub session: OpenPlatformSessionConfig,
    /// API Key 配置
    #[serde(default)]
    pub api_key: OpenPlatformApiKeyConfig,
}

impl OpenPlatformConfig {
    const fn default_enabled() -> bool {
        false
    }
    fn default_sqlite_path() -> String {
        "./resources/open_platform.db".to_string()
    }
    const fn default_sqlite_wal() -> bool {
        true
    }
}

impl Default for OpenPlatformConfig {
    fn default() -> Self {
        Self {
            enabled: Self::default_enabled(),
            sqlite_path: Self::default_sqlite_path(),
            sqlite_wal: Self::default_sqlite_wal(),
            github: OpenPlatformGithubConfig::default(),
            session: OpenPlatformSessionConfig::default(),
            api_key: OpenPlatformApiKeyConfig::default(),
        }
    }
}
/// CORS 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorsConfig {
    /// 是否启用 CORS
    #[serde(default = "CorsConfig::default_enabled")]
    pub enabled: bool,
    /// 允许的 Origin 列表（支持 "*" 表示任意）
    #[serde(default)]
    pub allowed_origins: Vec<String>,
    /// 允许的方法列表（支持 "*" 表示任意）
    #[serde(default)]
    pub allowed_methods: Vec<String>,
    /// 允许的请求头列表（支持 "*" 表示任意）
    #[serde(default)]
    pub allowed_headers: Vec<String>,
    /// 暴露的响应头列表（支持 "*" 表示任意）
    #[serde(default)]
    pub expose_headers: Vec<String>,
    /// 是否允许携带凭证（Cookie/Authorization）
    #[serde(default = "CorsConfig::default_allow_credentials")]
    pub allow_credentials: bool,
    /// 预检缓存时间（秒）
    #[serde(default)]
    pub max_age_secs: Option<u64>,
}

impl CorsConfig {
    const fn default_enabled() -> bool {
        false
    }

    const fn default_allow_credentials() -> bool {
        false
    }
}

impl Default for CorsConfig {
    fn default() -> Self {
        Self {
            enabled: Self::default_enabled(),
            allowed_origins: Vec::new(),
            allowed_methods: Vec::new(),
            allowed_headers: Vec::new(),
            expose_headers: Vec::new(),
            allow_credentials: Self::default_allow_credentials(),
            max_age_secs: None,
        }
    }
}

/// 网关边缘防护配置（限流 / 请求超时 / 请求体上限）
///
/// 注意：这些中间件会新增对外响应语义（429 / 504 / 413），属对外契约 C1 的
/// **受控变更**（见 `docs/adr/`）。默认全部宽松/关闭，正常流量零感知。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LimitsConfig {
    /// 是否启用全站限流（默认关闭，上线先以宽松值试跑再开）
    #[serde(default = "LimitsConfig::default_rate_limit_enabled")]
    pub rate_limit_enabled: bool,
    /// 全局每 IP 每分钟请求上限
    #[serde(default = "LimitsConfig::default_rate_limit_per_minute")]
    pub rate_limit_per_minute: u32,
    /// 昂贵端点（图片渲染/存档/搜索）每 IP 每分钟请求上限
    #[serde(default = "LimitsConfig::default_expensive_rate_limit_per_minute")]
    pub expensive_rate_limit_per_minute: u32,
    /// 单请求处理超时（秒），超时返回 504
    #[serde(default = "LimitsConfig::default_request_timeout_secs")]
    pub request_timeout_secs: u64,
    /// 请求体最大字节数，超限返回 413
    #[serde(default = "LimitsConfig::default_max_body_bytes")]
    pub max_body_bytes: u64,
    /// 是否信任 X-Forwarded-For / X-Real-IP 作为客户端 IP（网关在反代/CDN 后应开启）
    #[serde(default = "LimitsConfig::default_trust_forwarded_for")]
    pub trust_forwarded_for: bool,
}

impl LimitsConfig {
    const fn default_rate_limit_enabled() -> bool {
        false
    }

    const fn default_rate_limit_per_minute() -> u32 {
        600
    }

    const fn default_expensive_rate_limit_per_minute() -> u32 {
        60
    }

    const fn default_request_timeout_secs() -> u64 {
        30
    }

    const fn default_max_body_bytes() -> u64 {
        2_097_152
    }

    const fn default_trust_forwarded_for() -> bool {
        true
    }
}

impl Default for LimitsConfig {
    fn default() -> Self {
        Self {
            rate_limit_enabled: Self::default_rate_limit_enabled(),
            rate_limit_per_minute: Self::default_rate_limit_per_minute(),
            expensive_rate_limit_per_minute: Self::default_expensive_rate_limit_per_minute(),
            request_timeout_secs: Self::default_request_timeout_secs(),
            max_body_bytes: Self::default_max_body_bytes(),
            trust_forwarded_for: Self::default_trust_forwarded_for(),
        }
    }
}

/// TapTap 版本枚举
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TapTapVersion {
    /// 大陆版
    #[default]
    CN,
    /// 国际版
    Global,
}

/// TapTap API 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TapTapConfig {
    /// 设备码请求端点
    pub device_code_endpoint: String,
    /// Token交换端点
    pub token_endpoint: String,
    /// 用户基本信息端点
    pub user_info_endpoint: String,
    /// LeanCloud API Base URL
    pub leancloud_base_url: String,
    /// LeanCloud App ID
    pub leancloud_app_id: String,
    /// LeanCloud App Key
    pub leancloud_app_key: String,
}

/// 多版本 TapTap 配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TapTapMultiConfig {
    /// 大陆版配置
    pub cn: TapTapConfig,
    /// 国际版配置
    pub global: TapTapConfig,
    /// 默认版本
    pub default_version: TapTapVersion,
}

impl TapTapMultiConfig {
    /// 根据请求参数解析对应的 TapTap 配置，未指定时回落到默认版本。
    #[must_use]
    pub fn resolve(&self, version: Option<&str>) -> &TapTapConfig {
        let version = version.map(str::trim);
        if let Some(version) = version {
            if version.eq_ignore_ascii_case("global") {
                return &self.global;
            }
            if version.eq_ignore_ascii_case("cn") {
                return &self.cn;
            }
        }

        match self.default_version {
            TapTapVersion::CN => &self.cn,
            TapTapVersion::Global => &self.global,
        }
    }
}

/// 品牌/展示配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandingConfig {
    /// 右下角自定义文字（留空则不显示）
    #[serde(default)]
    pub footer_text: String,

    /// 图片底部非官方声明（同人规范条例要求；留空则不显示）
    #[serde(default = "default_disclaimer_text")]
    pub disclaimer_text: String,
}

/// 非官方声明的默认文案（官方同人规范条例要求常驻展示）
#[must_use]
pub fn default_disclaimer_text() -> String {
    "本项目为非官方玩家项目，与南京鸽游网络有限公司及《Phigros》官方不存在授权、合作或运营关系。"
        .to_string()
}

impl Default for BrandingConfig {
    fn default() -> Self {
        Self {
            footer_text: String::new(),
            disclaimer_text: default_disclaimer_text(),
        }
    }
}

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub resources: ResourcesConfig,
    pub logging: LoggingConfig,
    pub api: ApiConfig,
    /// CORS 配置
    #[serde(default)]
    pub cors: CorsConfig,
    /// TapTap API 配置（多版本）
    #[serde(default)]
    pub taptap: TapTapMultiConfig,
    /// 统计配置
    #[serde(default)]
    pub stats: StatsConfig,
    /// 会话令牌配置
    #[serde(default)]
    pub session: SessionConfig,
    /// 外部分析/委托授权配置
    #[serde(default)]
    pub delegation: DelegationConfig,
    /// 开放平台配置
    #[serde(default)]
    pub open_platform: OpenPlatformConfig,
    /// 品牌/展示配置
    #[serde(default)]
    pub branding: BrandingConfig,
    /// 水印配置
    #[serde(default)]
    pub watermark: WatermarkConfig,
    /// 图片渲染配置
    #[serde(default)]
    pub image: ImageRenderConfig,
    /// /save 接口防护配置（下载/解压/entry 上限）
    #[serde(default)]
    pub save: SaveLimitsConfig,
    /// 优雅退出配置
    #[serde(default)]
    pub shutdown: ShutdownConfig,
    /// 排行榜配置（纯文字）
    #[serde(default)]
    pub leaderboard: LeaderboardConfig,
    /// Sentry 错误监控配置（DSN 为空 = 禁用；环境变量 `APP_SENTRY_DSN` 覆盖）
    #[serde(default)]
    pub sentry: SentryConfig,
    /// 网关边缘防护（限流 / 请求超时 / 请求体上限）
    #[serde(default)]
    pub limits: LimitsConfig,
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn format_salt_prefix(salt: Option<&str>) -> Option<String> {
    salt.map(|s| format!("{}...", s.chars().take(4).collect::<String>()))
}

/// 显式应用所有文档声明的 `APP_*` 环境变量覆盖。
///
/// `config::Environment::with_prefix("APP").separator("_")` 会把每个下划线拆成层级
/// （如 `APP_STATS_USER_HASH_SALT` → `stats.user.hash.salt`），且无法覆盖 TOML 中
/// 已写入的 `""` 占位；`try_parsing(true)` 还会把全数字密钥解析为数值丢失前导零。
/// 在保留既有 `config::Environment` 兼容性的同时，在此显式补齐所有 `snake_case` 键。
fn apply_env_overrides(config: &mut AppConfig) {
    if let Some(v) = non_empty_env("APP_STATS_USER_HASH_SALT") {
        config.stats.user_hash_salt = Some(v);
    }
    if let Some(v) = non_empty_env("APP_STATS_SQLITE_PATH") {
        config.stats.sqlite_path = v;
    }
    if let Ok(raw) = std::env::var("APP_STATS_STATE_DB_PATH") {
        let trimmed = raw.trim().to_string();
        config.stats.state_db_path = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        };
    }
    if let Some(v) = non_empty_env("APP_SESSION_JWT_SECRET") {
        config.session.jwt_secret = v;
    }
    if let Some(v) = non_empty_env("APP_SESSION_EXCHANGE_SHARED_SECRET") {
        config.session.exchange_shared_secret = v;
    }
    if let Some(v) = non_empty_env("APP_RESOURCES_INFO_BASE_URL") {
        config.resources.info_base_url = Some(v);
    }
    if let Some(v) = non_empty_env("APP_RESOURCES_ILLUSTRATION_SIGNING_KEY") {
        config
            .resources
            .illustration_signing
            .get_or_insert_with(IllustrationSigningConfig::default)
            .key = v;
    }
    if let Some(v) = non_empty_env("APP_IMAGE_SIGNING_KEY") {
        config.image.signing.key = v;
    }
    if let Some(v) = non_empty_env("APP_IMAGE_ED25519_SEED") {
        config.image.signing.ed25519_seed_hex = v;
    }
    if let Some(v) = non_empty_env("APP_IMAGE_MERKLE_SALT") {
        config.image.signing.merkle_salt = v;
    }
    if let Some(v) = non_empty_env("APP_DELEGATION_CLIENT_SECRET") {
        config.delegation.client_secret = v;
    }
    if let Some(v) = non_empty_env("APP_DELEGATION_CREDENTIAL_KEY") {
        config.delegation.credential_key = v;
    }
    if let Some(v) = non_empty_env("APP_OPEN_PLATFORM_GITHUB_CLIENT_ID") {
        config.open_platform.github.client_id = v;
    }
    if let Some(v) = non_empty_env("APP_OPEN_PLATFORM_GITHUB_CLIENT_SECRET") {
        config.open_platform.github.client_secret = v;
    }
    if let Some(v) = non_empty_env("APP_OPEN_PLATFORM_GITHUB_REDIRECT_URI") {
        config.open_platform.github.redirect_uri = v;
    }
    if let Some(v) = non_empty_env("APP_OPEN_PLATFORM_SESSION_JWT_SECRET") {
        config.open_platform.session.jwt_secret = v;
    }
    if let Some(v) = non_empty_env("APP_OPEN_PLATFORM_API_KEY_HASH_SECRET") {
        config.open_platform.api_key.hash_secret = v;
    }
    if let Some(v) = non_empty_env("APP_LEADERBOARD_ADMIN_TOKENS") {
        let tokens: Vec<String> = v
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !tokens.is_empty() {
            config.leaderboard.admin_tokens = tokens;
        }
    }
}

impl AppConfig {
    /// 从配置文件加载配置，支持环境变量覆盖
    pub fn load() -> Result<Self, ConfigError> {
        let config_path = Self::get_config_path();

        tracing::info!("正在从 {:?} 加载配置文件", config_path);

        let builder = ConfigBuilder::builder()
            // 加载配置文件
            .add_source(File::with_name(&config_path.to_string_lossy()))
            // 支持环境变量覆盖，例如：APP_API_PREFIX
            .add_source(
                Environment::with_prefix("APP")
                    .separator("_")
                    .try_parsing(true),
            )
            .build()?;

        let mut config: Self = builder.try_deserialize()?;
        apply_env_overrides(&mut config);

        // 调试：打印 user_hash_salt 配置状态
        tracing::debug!(
            "配置加载完成: user_hash_salt = {:?}",
            format_salt_prefix(config.stats.user_hash_salt.as_deref())
        );

        Ok(config)
    }

    /// 获取全局配置单例
    #[allow(clippy::expect_used)] // 启动时 init_global() 必须已调用
    pub fn global() -> &'static AppConfig {
        CONFIG.get().expect("配置未初始化，请先调用 init_global()")
    }

    /// 获取全局配置单例（未初始化时返回 `None`）。
    ///
    /// 供"配置是可选加速项、缺席须有回退"的底层组件使用（例如字体目录解析：
    /// 配置未就绪时退回进程工作目录/可执行文件目录的历史约定，而不是 panic）。
    #[must_use]
    pub fn try_global() -> Option<&'static AppConfig> {
        CONFIG.get()
    }

    /// 初始化全局配置
    pub fn init_global() -> Result<(), ConfigError> {
        let config = Self::load()?;
        // v4-beta Ed25519 公钥日志（便于分发）
        if let Some(pk) = config.image.signing.effective_ed25519_public_key() {
            tracing::info!("Ed25519 公钥（v4-beta 签名验证用）: {pk}");
        }
        CONFIG
            .set(config)
            .map_err(|_| ConfigError::Message("配置已经被初始化".to_string()))?;
        Ok(())
    }

    /// 获取配置文件路径。
    ///
    /// 优先读取 `config.toml`（本地部署配置，不纳入版本控制）；
    /// 若不存在则回退到 `config.example.toml`（模板，纳入 git）。
    fn get_config_path() -> PathBuf {
        let local = PathBuf::from("config.toml");
        if local.exists() {
            return local;
        }
        PathBuf::from("config.example.toml")
    }

    /// 获取服务器监听地址
    #[must_use]
    pub fn server_addr(&self) -> String {
        format!("{}:{}", self.server.host, self.server.port)
    }

    /// 获取资源文件夹路径
    #[must_use]
    pub fn resources_path(&self) -> PathBuf {
        PathBuf::from(&self.resources.base_path)
    }

    /// 获取曲绘文件夹完整路径
    #[must_use]
    pub fn illustration_path(&self) -> PathBuf {
        self.resources_path()
            .join(&self.resources.illustration_folder)
    }

    /// 获取 info 数据目录
    #[must_use]
    pub fn info_path(&self) -> PathBuf {
        PathBuf::from(&self.resources.info_path)
    }
}

impl Default for TapTapConfig {
    fn default() -> Self {
        Self {
            device_code_endpoint: "https://www.taptap.com/oauth2/v1/device/code".to_string(),
            token_endpoint: "https://www.taptap.cn/oauth2/v1/token".to_string(),
            user_info_endpoint: "https://open.tapapis.cn/account/basic-info/v1".to_string(),
            leancloud_base_url: "https://rak3ffdi.cloud.tds1.tapapis.cn/1.1".to_string(),
            leancloud_app_id: "rAK3FfdieFob2Nn8Am".to_string(),
            leancloud_app_key: "Qr9AEqtuoSVS3zeD6iVbM4ZC0AtkJcQ89tywVyi0".to_string(),
        }
    }
}

impl Default for TapTapMultiConfig {
    fn default() -> Self {
        Self {
            cn: TapTapConfig::default(),
            global: TapTapConfig {
                device_code_endpoint: "https://www.taptap.io/oauth2/v1/device/code".to_string(),
                token_endpoint: "https://www.taptap.io/oauth2/v1/token".to_string(),
                user_info_endpoint: "https://open.tapapis.io/account/basic-info/v1".to_string(),
                leancloud_base_url: "https://kviehlel.cloud.ap-sg.tapapis.com/1.1".to_string(),
                leancloud_app_id: "kviehleldgxsagpozb".to_string(),
                leancloud_app_key: "tG9CTm0LDD736k9HMM9lBZrbeBGRmUkjSfNLDNib".to_string(),
            },
            default_version: TapTapVersion::default(),
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig {
                host: "0.0.0.0".to_string(),
                port: 3939,
            },
            resources: ResourcesConfig {
                base_path: "./resources".to_string(),
                illustration_repo: "https://github.com/Catrong/phi-plugin-ill".to_string(),
                illustration_folder: "phi-plugin-ill".to_string(),
                illustration_external_base_url: None,
                external_illustration_dir_mode:
                    ResourcesConfig::default_external_illustration_dir_mode(),
                external_illustration_ext: ResourcesConfig::default_external_illustration_ext(),
                illustration_repo_auto_sync: ResourcesConfig::default_illustration_repo_auto_sync(),
                info_path: "./info".to_string(),
                info_base_url: None,
                illustration_signing: None,
            },
            logging: LoggingConfig {
                level: "info".to_string(),
                format: "full".to_string(),
            },
            api: ApiConfig {
                prefix: "/api/v2".to_string(),
            },
            cors: CorsConfig::default(),
            taptap: TapTapMultiConfig::default(),
            stats: StatsConfig::default(),
            session: SessionConfig::default(),
            delegation: DelegationConfig::default(),
            open_platform: OpenPlatformConfig::default(),
            branding: BrandingConfig::default(),
            watermark: WatermarkConfig::default(),
            image: ImageRenderConfig::default(),
            save: SaveLimitsConfig::default(),
            shutdown: ShutdownConfig::default(),
            leaderboard: LeaderboardConfig::default(),
            sentry: SentryConfig::default(),
            limits: LimitsConfig::default(),
        }
    }
}

/// 图片内容签名配置（嵌入 SVG 的 HMAC 签名，供前端与第三方验证真伪）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageSigningConfig {
    /// 是否启用图片签名
    #[serde(default = "ImageSigningConfig::default_enabled")]
    pub enabled: bool,
    /// HMAC-SHA256 签名密钥（v3）
    #[serde(default)]
    pub key: String,
    /// 签名有效窗口期（秒），超出窗口的签名视为过期（0=不限制）
    #[serde(default = "ImageSigningConfig::default_ttl_secs")]
    pub ttl_secs: u64,
    /// 是否公开验证端点（GET /verify）
    #[serde(default = "ImageSigningConfig::default_public_verify")]
    pub public_verify: bool,

    // ── v4-beta 非对称签名 ──
    /// Ed25519 签名密钥种子（64 hex = 32 bytes），为空时回退到 v3 HMAC。
    /// 配置文件 / 环境变量 `APP_IMAGE_ED25519_SEED` 均可设置。
    #[serde(default = "ImageSigningConfig::default_ed25519_seed")]
    pub ed25519_seed_hex: String,
    /// Ed25519 公钥（64 hex = 32 bytes）。不填则从 seed 自动派生并在启动时打印日志。
    #[serde(default)]
    pub ed25519_public_key_hex: String,
    /// HMAC-SHA256 盐值，用于盲化 Merkle 叶子哈希，防预计算攻击。
    /// 为空时使用 `key` 字段作为盐（向后兼容）；也可独立设置。
    #[serde(default)]
    pub merkle_salt: String,
}

impl ImageSigningConfig {
    const fn default_enabled() -> bool {
        false
    }
    const fn default_ttl_secs() -> u64 {
        0
    }
    const fn default_public_verify() -> bool {
        false
    }
    fn default_ed25519_seed() -> String {
        std::env::var("APP_IMAGE_ED25519_SEED").unwrap_or_default()
    }
    fn default_key() -> String {
        std::env::var("APP_IMAGE_SIGNING_KEY").unwrap_or_default()
    }

    /// 返回可用的签名密钥；优先使用环境变量，其次配置文件。
    #[must_use]
    pub fn effective_key(&self) -> Option<&str> {
        let k = self.key.trim();
        if k.is_empty() { None } else { Some(k) }
    }

    /// 返回 Ed25519 种子（32 bytes），从 hex 解码。
    #[must_use]
    pub fn effective_ed25519_seed(&self) -> Option<[u8; 32]> {
        let hex_str = if self.ed25519_seed_hex.trim().is_empty() {
            std::env::var("APP_IMAGE_ED25519_SEED").ok()?
        } else {
            self.ed25519_seed_hex.trim().to_string()
        };
        let bytes = hex::decode(hex_str.trim()).ok()?;
        bytes.try_into().ok()
    }

    /// 返回 Merkle 叶子盐值，优先使用独立配置，其次使用 `key`。
    #[must_use]
    pub fn effective_merkle_salt(&self) -> &str {
        let salt = self.merkle_salt.trim();
        if salt.is_empty() {
            self.key.trim()
        } else {
            salt
        }
    }

    /// 是否实际可用（已启用 + 有密钥或 Ed25519 种子）。
    #[must_use]
    pub fn is_usable(&self) -> bool {
        self.enabled && (self.effective_key().is_some() || self.effective_ed25519_seed().is_some())
    }

    /// 是否启用 v4-beta（Ed25519 非对称签名）。
    #[must_use]
    pub fn is_v4_usable(&self) -> bool {
        self.enabled && self.effective_ed25519_seed().is_some()
    }

    /// 获取 Ed25519 公钥（64 hex）。优先用显式配置，否则从 seed 派生。
    /// 仅在 v4 可用时返回 Some。
    #[must_use]
    pub fn effective_ed25519_public_key(&self) -> Option<String> {
        if !self.ed25519_public_key_hex.trim().is_empty() {
            return Some(self.ed25519_public_key_hex.trim().to_string());
        }
        let seed = self.effective_ed25519_seed()?;
        let sk = ed25519_dalek::SigningKey::from_bytes(&seed);
        let pk = sk.verifying_key();
        Some(hex::encode(pk.as_bytes()))
    }
}

impl Default for ImageSigningConfig {
    fn default() -> Self {
        Self {
            enabled: Self::default_enabled(),
            key: Self::default_key(),
            ttl_secs: Self::default_ttl_secs(),
            public_verify: Self::default_public_verify(),
            ed25519_seed_hex: Self::default_ed25519_seed(),
            ed25519_public_key_hex: String::new(),
            merkle_salt: String::new(),
        }
    }
}

/// 图片渲染配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageRenderConfig {
    /// 是否优先速度渲染（OptimizeSpeed），提升栅格化性能，可能略降画质
    #[serde(default)]
    pub optimize_speed: bool,
    /// 是否启用图片缓存（BN/单曲）
    #[serde(default = "ImageRenderConfig::default_cache_enabled")]
    pub cache_enabled: bool,
    /// 缓存最大容量（字节），按图片字节大小加权
    #[serde(default = "ImageRenderConfig::default_cache_max_bytes")]
    pub cache_max_bytes: u64,
    /// 缓存 TTL（秒）
    #[serde(default = "ImageRenderConfig::default_cache_ttl")]
    pub cache_ttl_secs: u64,
    /// 缓存 TTI（秒）
    #[serde(default = "ImageRenderConfig::default_cache_tti")]
    pub cache_tti_secs: u64,
    /// 并发渲染许可数（0=自动，取 CPU 核心数）
    #[serde(default)]
    pub max_parallel: u32,
    /// 用户自报成绩 BN：scores 条数硬上限（0=不限制，不建议）
    #[serde(default = "ImageRenderConfig::default_max_user_scores")]
    pub max_user_scores: u32,
    /// 图片内容签名配置
    #[serde(default)]
    pub signing: ImageSigningConfig,
}

impl ImageRenderConfig {
    const fn default_cache_enabled() -> bool {
        true
    }
    const fn default_cache_max_bytes() -> u64 {
        100 * 1024 * 1024
    }
    const fn default_cache_ttl() -> u64 {
        60
    }
    const fn default_cache_tti() -> u64 {
        30
    }
    const fn default_max_user_scores() -> u32 {
        500
    }
}

impl Default for ImageRenderConfig {
    fn default() -> Self {
        Self {
            optimize_speed: false,
            cache_enabled: Self::default_cache_enabled(),
            cache_max_bytes: Self::default_cache_max_bytes(),
            cache_ttl_secs: Self::default_cache_ttl(),
            cache_tti_secs: Self::default_cache_tti(),
            max_parallel: 0,
            max_user_scores: Self::default_max_user_scores(),
            signing: ImageSigningConfig::default(),
        }
    }
}

/// /save 接口资源上限配置（用于 P0 级防护）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveLimitsConfig {
    /// 下载存档最大字节数（超限直接拒绝）
    #[serde(default = "SaveLimitsConfig::default_max_download_bytes")]
    pub max_download_bytes: u64,
    /// 解压后最大字节数（gzip/zlib）
    #[serde(default = "SaveLimitsConfig::default_max_decompress_bytes")]
    pub max_decompress_bytes: u64,
    /// 单个 zip entry 最大字节数
    #[serde(default = "SaveLimitsConfig::default_max_zip_entry_bytes")]
    pub max_zip_entry_bytes: u64,
    /// zip 内允许的最大 entry 数
    #[serde(default = "SaveLimitsConfig::default_max_zip_entries")]
    pub max_zip_entries: u32,
    /// 是否启用 /save 解析结果缓存
    #[serde(default = "SaveLimitsConfig::default_cache_enabled")]
    pub cache_enabled: bool,
    /// /save 缓存最大条目数（0=禁用）
    #[serde(default = "SaveLimitsConfig::default_cache_max_entries")]
    pub cache_max_entries: u64,
    /// /save 缓存 TTL（秒）
    #[serde(default = "SaveLimitsConfig::default_cache_ttl_secs")]
    pub cache_ttl_secs: u64,
    /// /save 缓存 TTI（秒）
    #[serde(default = "SaveLimitsConfig::default_cache_tti_secs")]
    pub cache_tti_secs: u64,
    /// PBKDF2 rounds 下限（防止异常小值）
    #[serde(default = "SaveLimitsConfig::default_pbkdf2_rounds_min")]
    pub pbkdf2_rounds_min: u32,
    /// PBKDF2 rounds 上限（防止异常大值）
    #[serde(default = "SaveLimitsConfig::default_pbkdf2_rounds_max")]
    pub pbkdf2_rounds_max: u32,
}

impl SaveLimitsConfig {
    const fn default_max_download_bytes() -> u64 {
        64 * 1024 * 1024
    }

    const fn default_max_decompress_bytes() -> u64 {
        64 * 1024 * 1024
    }

    const fn default_max_zip_entry_bytes() -> u64 {
        32 * 1024 * 1024
    }

    const fn default_max_zip_entries() -> u32 {
        16
    }

    const fn default_cache_enabled() -> bool {
        true
    }

    const fn default_cache_max_entries() -> u64 {
        512
    }

    const fn default_cache_ttl_secs() -> u64 {
        120
    }

    const fn default_cache_tti_secs() -> u64 {
        60
    }

    const fn default_pbkdf2_rounds_min() -> u32 {
        1_000
    }

    const fn default_pbkdf2_rounds_max() -> u32 {
        100_000
    }
}

impl Default for SaveLimitsConfig {
    fn default() -> Self {
        Self {
            max_download_bytes: Self::default_max_download_bytes(),
            max_decompress_bytes: Self::default_max_decompress_bytes(),
            max_zip_entry_bytes: Self::default_max_zip_entry_bytes(),
            max_zip_entries: Self::default_max_zip_entries(),
            cache_enabled: Self::default_cache_enabled(),
            cache_max_entries: Self::default_cache_max_entries(),
            cache_ttl_secs: Self::default_cache_ttl_secs(),
            cache_tti_secs: Self::default_cache_tti_secs(),
            pbkdf2_rounds_min: Self::default_pbkdf2_rounds_min(),
            pbkdf2_rounds_max: Self::default_pbkdf2_rounds_max(),
        }
    }
}

/// 统计归档配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatsArchiveConfig {
    /// 是否启用 Parquet 归档
    #[serde(default = "StatsArchiveConfig::default_parquet")]
    pub parquet: bool,
    /// 归档目录
    #[serde(default = "StatsArchiveConfig::default_dir")]
    pub dir: String,
    /// 压缩算法：none|zstd|snappy（仅对 Parquet 生效）
    #[serde(default = "StatsArchiveConfig::default_compress")]
    pub compress: String,
}

impl StatsArchiveConfig {
    const fn default_parquet() -> bool {
        true
    }
    fn default_dir() -> String {
        "./resources/stats/v1/events".to_string()
    }
    fn default_compress() -> String {
        "zstd".to_string()
    }
}

impl Default for StatsArchiveConfig {
    fn default() -> Self {
        Self {
            parquet: true,
            dir: Self::default_dir(),
            compress: Self::default_compress(),
        }
    }
}

/// 统计配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatsConfig {
    /// 是否启用统计
    #[serde(default = "StatsConfig::default_enabled")]
    pub enabled: bool,
    /// 起始统计时间（ISO8601 可选），早于此时间的事件可忽略
    #[serde(default)]
    pub start_at: Option<String>,
    /// 存储类型：sqlite
    #[serde(default = "StatsConfig::default_storage")]
    pub storage: String,
    /// SQLite 文件路径
    #[serde(default = "StatsConfig::default_sqlite_path")]
    pub sqlite_path: String,
    /// D1（ADR-0002）：领域库文件路径（leaderboard/资料/存档/封禁/会话 等 8 张表）。
    /// None/空 = 单文件兼容模式（全部表在 sqlite_path，历史行为）；
    /// 设置后分库（迁移前先运行 impl-storage 的 db_split 工具，切勿在未迁移的旧库上直接启用）。
    #[serde(default, alias = "state-db-path", alias = "stateDbPath")]
    pub state_db_path: Option<String>,
    /// 是否启用 WAL
    #[serde(default = "StatsConfig::default_sqlite_wal")]
    pub sqlite_wal: bool,
    /// 批量大小
    #[serde(default = "StatsConfig::default_batch_size")]
    pub batch_size: usize,
    /// 刷新间隔（毫秒）
    #[serde(default = "StatsConfig::default_flush_ms")]
    pub flush_interval_ms: u64,
    /// 热数据保留天数
    #[serde(default = "StatsConfig::default_retention_days")]
    pub retention_hot_days: u32,
    /// 归档配置
    #[serde(default)]
    pub archive: StatsArchiveConfig,
    /// 用户哈希盐
    #[serde(default, alias = "user-hash-salt", alias = "userHashSalt")]
    pub user_hash_salt: Option<String>,
    /// 展示统计的时区（IANA 名称，如 Asia/Shanghai）
    #[serde(default = "StatsConfig::default_timezone")]
    pub timezone: String,
    /// 每日聚合与归档时间（本地时区，如 "03:00"）
    #[serde(default = "StatsConfig::default_daily_time")]
    pub daily_aggregate_time: String,
    /// D5 保留策略（opt-in）：每个用户保留的存档提交最近条数；0 = 不清理（默认）。
    /// >0 时每日聚合循环内清理超限旧行（影响 RKS 历史接口可回溯长度，见 ADR-0003）。
    #[serde(default = "StatsConfig::default_save_submissions_retention_per_user")]
    pub save_submissions_retention_per_user: u32,
    /// D1/ADR-0002：统计库连接池最大连接数（默认 8）。
    #[serde(default = "StatsConfig::default_pool_max_connections")]
    pub pool_max_connections: u32,
    /// D1/ADR-0002：领域库（state.db）连接池最大连接数（默认 4）。
    #[serde(default = "StatsConfig::default_state_pool_max_connections")]
    pub state_pool_max_connections: u32,
    /// 连接池获取连接超时（秒，默认 10）。
    #[serde(default = "StatsConfig::default_acquire_timeout_secs")]
    pub sqlite_acquire_timeout_secs: u64,
}

impl StatsConfig {
    const fn default_enabled() -> bool {
        true
    }
    fn default_storage() -> String {
        "sqlite".to_string()
    }
    fn default_sqlite_path() -> String {
        "./resources/usage_stats.db".to_string()
    }
    const fn default_sqlite_wal() -> bool {
        true
    }
    const fn default_batch_size() -> usize {
        100
    }
    const fn default_flush_ms() -> u64 {
        1000
    }
    const fn default_retention_days() -> u32 {
        180
    }
    fn default_timezone() -> String {
        "Asia/Shanghai".to_string()
    }
    fn default_daily_time() -> String {
        "03:00".to_string()
    }
    const fn default_save_submissions_retention_per_user() -> u32 {
        0
    }
    const fn default_pool_max_connections() -> u32 {
        8
    }
    const fn default_state_pool_max_connections() -> u32 {
        4
    }
    const fn default_acquire_timeout_secs() -> u64 {
        10
    }
}

impl Default for StatsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            start_at: None,
            storage: Self::default_storage(),
            sqlite_path: Self::default_sqlite_path(),
            state_db_path: None,
            sqlite_wal: true,
            batch_size: Self::default_batch_size(),
            flush_interval_ms: Self::default_flush_ms(),
            retention_hot_days: Self::default_retention_days(),
            archive: StatsArchiveConfig::default(),
            user_hash_salt: None,
            timezone: Self::default_timezone(),
            daily_aggregate_time: Self::default_daily_time(),
            save_submissions_retention_per_user: Self::default_save_submissions_retention_per_user(
            ),
            pool_max_connections: Self::default_pool_max_connections(),
            state_pool_max_connections: Self::default_state_pool_max_connections(),
            sqlite_acquire_timeout_secs: Self::default_acquire_timeout_secs(),
        }
    }
}

/// 水印配置（默认启用显式与隐式水印）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatermarkConfig {
    #[serde(default = "WatermarkConfig::default_explicit")]
    pub explicit_badge: bool,
    #[serde(default = "WatermarkConfig::default_implicit")]
    pub implicit_pixel: bool,
    /// 静态解除口令（为空或缺省则不启用）
    #[serde(default)]
    pub unlock_static: Option<String>,
    /// 是否启用动态解除口令（打印在日志中）
    #[serde(default)]
    pub unlock_dynamic: bool,
    /// 动态口令盐值
    #[serde(default = "WatermarkConfig::default_salt")]
    pub dynamic_salt: String,
    /// 动态口令有效期（秒）
    #[serde(default = "WatermarkConfig::default_ttl")]
    pub dynamic_ttl_secs: u64,
    /// 参与动态口令的可选密钥（提高口令复杂度）
    #[serde(default)]
    pub dynamic_secret: Option<String>,
    /// 生成口令的长度（从hex哈希前缀截取）
    #[serde(default = "WatermarkConfig::default_code_len")]
    pub dynamic_length: usize,
}

impl WatermarkConfig {
    const fn default_explicit() -> bool {
        true
    }
    const fn default_implicit() -> bool {
        true
    }
    fn default_salt() -> String {
        "phi".to_string()
    }
    const fn default_ttl() -> u64 {
        600
    }
    const fn default_code_len() -> usize {
        8
    }

    /// 校验解除口令（静态或动态）
    #[must_use]
    pub fn is_unlock_valid(&self, input: Option<&str>) -> bool {
        let Some(pwd) = input else {
            return false;
        };
        if let Some(st) = &self.unlock_static
            && !st.is_empty()
            && pwd == st
        {
            return true;
        }
        if self.unlock_dynamic
            && let Some(cur) = self.current_dynamic_code()
            && pwd.eq_ignore_ascii_case(&cur)
        {
            return true;
        }
        false
    }

    /// 计算当前窗口的动态口令
    #[must_use]
    pub fn current_dynamic_code(&self) -> Option<String> {
        if !self.unlock_dynamic {
            return None;
        }
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
        let ttl = self.dynamic_ttl_secs.max(1);
        let window = now / ttl;
        let salt = if self.dynamic_salt.is_empty() {
            "phi"
        } else {
            &self.dynamic_salt
        };
        let secret = self.dynamic_secret.as_deref().unwrap_or("");
        // 通过 盐值 + 时间窗口 + 可选密钥 计算 SHA-256 哈希，并截取前缀作为口令
        let input = format!("{salt}:{window}:{secret}");
        let hash = Sha256::digest(input.as_bytes());
        let hexed = hex::encode(hash);
        let len = self.dynamic_length.clamp(4, 64);
        Some(hexed[..len].to_string())
    }
}

impl Default for WatermarkConfig {
    fn default() -> Self {
        Self {
            explicit_badge: true,
            implicit_pixel: true,
            unlock_static: None,
            unlock_dynamic: false,
            dynamic_salt: Self::default_salt(),
            dynamic_ttl_secs: Self::default_ttl(),
            dynamic_secret: None,
            dynamic_length: Self::default_code_len(),
        }
    }
}

/// 优雅退出配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShutdownConfig {
    /// 优雅退出超时时间（秒）
    #[serde(default = "ShutdownConfig::default_timeout")]
    pub timeout_secs: u64,
    /// 是否启用强制退出
    #[serde(default = "ShutdownConfig::default_force")]
    pub force_quit: bool,
    /// 强制退出前的等待时间（秒）
    #[serde(default = "ShutdownConfig::default_force_delay")]
    pub force_delay_secs: u64,
    /// Linux systemd 看门狗配置
    #[serde(default)]
    pub watchdog: WatchdogConfig,
}

impl ShutdownConfig {
    const fn default_timeout() -> u64 {
        30
    }
    const fn default_force() -> bool {
        true
    }
    const fn default_force_delay() -> u64 {
        10
    }

    /// 获取优雅退出超时时间
    #[must_use]
    pub const fn timeout_duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.timeout_secs)
    }

    /// 获取强制退出等待时间
    #[must_use]
    pub const fn force_delay_duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.force_delay_secs)
    }
}

impl Default for ShutdownConfig {
    fn default() -> Self {
        Self {
            timeout_secs: Self::default_timeout(),
            force_quit: Self::default_force(),
            force_delay_secs: Self::default_force_delay(),
            watchdog: WatchdogConfig::default(),
        }
    }
}

/// systemd 看门狗配置
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchdogConfig {
    /// 是否启用看门狗
    #[serde(default = "WatchdogConfig::default_enabled")]
    pub enabled: bool,
    /// 看门狗超时时间（秒）
    #[serde(default = "WatchdogConfig::default_timeout")]
    pub timeout_secs: u64,
    /// 心跳间隔时间（秒）
    #[serde(default = "WatchdogConfig::default_interval")]
    pub interval_secs: u64,
}

impl WatchdogConfig {
    const fn default_enabled() -> bool {
        false
    }
    const fn default_timeout() -> u64 {
        60
    }
    const fn default_interval() -> u64 {
        10
    }

    /// 获取看门狗超时时间
    #[must_use]
    pub const fn timeout_duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.timeout_secs)
    }

    /// 获取心跳间隔时间
    #[must_use]
    pub const fn interval_duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.interval_secs)
    }

    /// 获取心跳间隔（纳秒，用于sd_notify）
    #[must_use]
    pub const fn interval_nanos(&self) -> u64 {
        self.interval_secs * 1_000_000_000
    }
}

impl Default for WatchdogConfig {
    fn default() -> Self {
        Self {
            enabled: Self::default_enabled(),
            timeout_secs: Self::default_timeout(),
            interval_secs: Self::default_interval(),
        }
    }
}

/// 排行榜配置（无图片，纯文字）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderboardConfig {
    /// 是否启用排行榜功能
    #[serde(default = "LeaderboardConfig::default_enabled")]
    pub enabled: bool,
    /// 是否允许公开资料
    #[serde(default = "LeaderboardConfig::default_allow_public")]
    pub allow_public: bool,
    /// 默认展示 RKS 构成（Best27+APTop3）
    #[serde(default = "LeaderboardConfig::default_show_rc")]
    pub default_show_rks_composition: bool,
    /// 默认展示 BestTop3
    #[serde(default = "LeaderboardConfig::default_show_b3")]
    pub default_show_best_top3: bool,
    /// 默认展示 APTop3
    #[serde(default = "LeaderboardConfig::default_show_ap3")]
    pub default_show_ap_top3: bool,
    /// 管理员令牌列表（Header: X-Admin-Token）
    #[serde(
        default = "LeaderboardConfig::default_admin_tokens",
        alias = "admin-tokens",
        alias = "adminTokens"
    )]
    pub admin_tokens: Vec<String>,
}

impl LeaderboardConfig {
    const fn default_enabled() -> bool {
        true
    }
    const fn default_allow_public() -> bool {
        true
    }
    const fn default_show_rc() -> bool {
        true
    }
    const fn default_show_b3() -> bool {
        true
    }
    const fn default_show_ap3() -> bool {
        true
    }
    fn default_admin_tokens() -> Vec<String> {
        if let Ok(raw) = std::env::var("APP_LEADERBOARD_ADMIN_TOKENS") {
            return raw
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
        Vec::new()
    }
}

impl Default for LeaderboardConfig {
    fn default() -> Self {
        Self {
            enabled: Self::default_enabled(),
            allow_public: Self::default_allow_public(),
            default_show_rks_composition: Self::default_show_rc(),
            default_show_best_top3: Self::default_show_b3(),
            default_show_ap_top3: Self::default_show_ap3(),
            admin_tokens: Self::default_admin_tokens(),
        }
    }
}

/// Sentry 错误监控配置（ADR-0005）。
///
/// DSN 未配置或为空串时监控完全禁用，进程内不产生任何 Sentry 开销；
/// 生产环境建议通过环境变量 `APP_SENTRY_DSN` 注入，DSN 不得进入版本库。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SentryConfig {
    /// Sentry 项目 DSN；空 = 禁用
    #[serde(default)]
    pub dsn: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::SentryConfig;

    /// config.toml 显式写了 `[sentry]` 段时，dsn 能正确反序列化。
    #[test]
    fn sentry_dsn_parses_from_toml_section() {
        let file = config::File::from_str(
            "[sentry]\ndsn = \"https://public@example.ingest.sentry.io/42\"",
            config::FileFormat::Toml,
        );
        let builder = config::Config::builder()
            .add_source(file)
            .build()
            .expect("配置源构建不应失败");
        let sentry: SentryConfig = builder.get("sentry").expect("sentry 段应存在");
        assert_eq!(
            sentry.dsn.as_deref(),
            Some("https://public@example.ingest.sentry.io/42")
        );
    }

    /// 环境变量覆盖路径：`APP_SENTRY_DSN` → `sentry.dsn`（与 `APP_API_PREFIX` 同一映射规则）。
    #[test]
    fn sentry_dsn_env_override_maps_to_sentry_dsn() {
        // edition 2024 下 set_var 为 unsafe；测试进程内独占该变量名，无并行冲突
        unsafe {
            std::env::set_var(
                "APP_SENTRY_DSN",
                "https://public@example.ingest.sentry.io/42",
            )
        };
        let builder = config::Config::builder()
            .add_source(
                config::Environment::with_prefix("APP")
                    .separator("_")
                    .try_parsing(true),
            )
            .build()
            .expect("环境变量源构建不应失败");
        let sentry: SentryConfig = builder
            .get("sentry")
            .expect("sentry 段应由 APP_SENTRY_DSN 生成");
        assert_eq!(
            sentry.dsn.as_deref(),
            Some("https://public@example.ingest.sentry.io/42")
        );
    }

    #[test]
    fn apply_env_overrides_populates_snake_case_secrets_over_empty_toml() {
        let mut cfg = super::AppConfig::default();
        cfg.stats.user_hash_salt = None;
        cfg.delegation.credential_key = String::new();
        cfg.resources.illustration_signing = Some(super::IllustrationSigningConfig::default());

        unsafe {
            std::env::set_var("APP_STATS_USER_HASH_SALT", "测试盐值xyz");
            std::env::set_var(
                "APP_DELEGATION_CREDENTIAL_KEY",
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            );
            std::env::set_var("APP_RESOURCES_ILLUSTRATION_SIGNING_KEY", "001234");
        }
        super::apply_env_overrides(&mut cfg);
        assert_eq!(cfg.stats.user_hash_salt.as_deref(), Some("测试盐值xyz"));
        assert_eq!(
            cfg.delegation.credential_key,
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        );
        assert_eq!(
            cfg.resources
                .illustration_signing
                .as_ref()
                .map(|s| s.key.as_str()),
            Some("001234")
        );
        // 非 ASCII 盐日志脱敏前缀不应 panic
        assert_eq!(
            super::format_salt_prefix(cfg.stats.user_hash_salt.as_deref()).as_deref(),
            Some("测试盐值...")
        );
        unsafe {
            std::env::remove_var("APP_STATS_USER_HASH_SALT");
            std::env::remove_var("APP_DELEGATION_CREDENTIAL_KEY");
            std::env::remove_var("APP_RESOURCES_ILLUSTRATION_SIGNING_KEY");
        }
    }
}
