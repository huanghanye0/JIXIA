use std::env;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

pub struct TestEnv {
    pub migrator_url: String,
    pub app_url: String,
}

pub fn load() -> Option<TestEnv> {
    let _guard = match ENV_LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let migrator = env::var("MIGRATOR_DATABASE_URL").ok();
    let app = env::var("DATABASE_URL").ok();
    match (migrator, app) {
        (None, None) => {
            println!(
                "RUNTIME_DB_TESTS_NOT_CONFIGURED: set MIGRATOR_DATABASE_URL and DATABASE_URL to run PostgreSQL 19 integration tests"
            );
            None
        }
        (Some(migrator_url), Some(app_url)) => {
            ensure_app_password(&app_url);
            Some(TestEnv {
                migrator_url,
                app_url,
            })
        }
        _ => panic!("MIGRATOR_DATABASE_URL and DATABASE_URL must be set together"),
    }
}

fn ensure_app_password(app_url: &str) {
    if env::var("JIXIA_APP_PASSWORD").is_ok() {
        return;
    }
    if let Some(password) = password_from_url(app_url) {
        env::set_var("JIXIA_APP_PASSWORD", password);
    }
}

fn password_from_url(url: &str) -> Option<String> {
    let scheme_end = url.find("://")? + 3;
    let rest = &url[scheme_end..];
    let authority_end = rest.find('@')?;
    let authority = &rest[..authority_end];
    let password_start = authority.find(':')? + 1;
    let password = &authority[password_start..];
    if password.is_empty() {
        None
    } else {
        Some(password.to_owned())
    }
}
