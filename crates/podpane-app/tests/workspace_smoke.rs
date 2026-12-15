use podpane_core::{APP_ID, APP_NAME, APP_VERSION, CoreError};
use podpane_engine::EngineError;
use podpane_platform::AppPaths;

#[test]
fn workspace_crates_link_and_resolve() {
    assert_eq!(APP_NAME, "Podpane");
    assert_eq!(APP_ID, "io.podpane.Podpane");
    assert!(!APP_VERSION.is_empty());

    let core_err = CoreError::InvalidConfig("sample".to_string());
    assert!(core_err.to_string().contains("sample"));

    let engine_err = EngineError::WriteLocked {
        host_alias: "prod".to_string(),
    };
    assert!(engine_err.to_string().contains("prod"));

    let paths = AppPaths::resolve();
    assert!(paths.is_ok());
}
