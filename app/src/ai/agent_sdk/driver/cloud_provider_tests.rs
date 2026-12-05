use std::collections::HashMap;
use std::ffi::OsString;

use super::gcp::GcpCloudProvider;
use super::{CloudProvider, collect_env_vars, load_providers};
use crate::ai::cloud_environments::{AwsProviderConfig, GcpProviderConfig, ProvidersConfig};

fn gcp_config(project_number: &str) -> GcpProviderConfig {
    GcpProviderConfig {
        project_number: project_number.to_string(),
        workload_identity_federation_pool_id: "pool".to_string(),
        workload_identity_federation_provider_id: "prov".to_string(),
        service_account_email: None,
    }
}

#[test]
fn extract_cloud_providers_empty_when_no_providers() {
    let config = ProvidersConfig {
        gcp: None,
        aws: None,
    };
    let providers = load_providers(&config, "run-1").unwrap();
    assert!(providers.is_empty());
}

#[test]
fn gcp_provider_env_vars() {
    let provider = GcpCloudProvider::new(&gcp_config("123456789"), "run-99").unwrap();
    let vars = provider.env_vars().unwrap();

    assert!(vars.contains_key(&OsString::from("GOOGLE_APPLICATION_CREDENTIALS")));
    assert_eq!(
        vars.get(&OsString::from("GOOGLE_EXTERNAL_ACCOUNT_ALLOW_EXECUTABLES")),
        Some(&OsString::from("1"))
    );
}

#[test]
fn extract_cloud_providers_creates_gcp_provider() {
    let config = ProvidersConfig {
        gcp: Some(gcp_config("111")),
        aws: None,
    };
    let providers = load_providers(&config, "run-1").unwrap();
    assert_eq!(providers.len(), 1);

    let vars = providers[0].env_vars().unwrap();
    assert!(vars.contains_key(&OsString::from("GOOGLE_APPLICATION_CREDENTIALS")));
}

#[test]
fn load_providers_ignores_aws_provider_config() {
    let config = ProvidersConfig {
        gcp: Some(gcp_config("222")),
        aws: Some(AwsProviderConfig {
            role_arn: "arn:aws:iam::999:role/R".to_string(),
        }),
    };
    let providers = load_providers(&config, "id-7").unwrap();
    assert_eq!(providers.len(), 1);

    let mut vars = HashMap::new();
    collect_env_vars(&providers, &mut vars).unwrap();

    assert!(vars.contains_key(&OsString::from("GOOGLE_APPLICATION_CREDENTIALS")));
    assert!(!vars.contains_key(&OsString::from("AWS_ROLE_ARN")));
    assert!(!vars.contains_key(&OsString::from("AWS_ROLE_SESSION_NAME")));
}
