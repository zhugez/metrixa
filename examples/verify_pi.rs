use metrixa::{
    Error, adapter,
    domain::*,
    runner::{Cancellation, Runner},
};
use std::{collections::BTreeMap, fs, path::PathBuf};
fn required(name: &str) -> metrixa::Result<String> {
    std::env::var(name).map_err(|_| {
        Error::Configuration(format!("set {name} for the bounded live Pi verification"))
    })
}
#[tokio::main]
async fn main() -> metrixa::Result<()> {
    let provider = required("METRIXA_PI_PROVIDER")?;
    let model = required("METRIXA_PI_MODEL")?;
    required("METRIXA_PI_API_KEY")?;
    let endpoint = std::env::var("METRIXA_PI_BASE_URL")
        .ok()
        .map(|base_url| PiEndpoint {
            base_url,
            api: std::env::var("METRIXA_PI_API").unwrap_or_else(|_| "openai-completions".into()),
            api_key_env: "METRIXA_PI_API_KEY".into(),
            context_window: 128_000,
            max_output_tokens: 1024,
        });
    let temp = tempfile::tempdir()?;
    let project = Project {
        schema_version: 1,
        name: "pi-smoke".into(),
        repository: temp.path().into(),
        reference: "HEAD".into(),
        data_dir: temp.path().join("evidence"),
        execution: ExecutionPolicy::Host { trusted: true },
        timeout_secs: 45,
        output_limit_bytes: 1_048_576,
        retain_workspaces: false,
    };
    let profile = AgentProfile {
        schema_version: 1,
        id: "pi-smoke".into(),
        agent: AgentConfig::Pi {
            executable: "pi".into(),
            provider,
            model,
            thinking: Some("off".into()),
            tools: vec!["write".into()],
            endpoint,
        },
        system_prompt: Some(
            "Complete the requested file edit. Use the write tool. Do not use other tools.".into(),
        ),
        skills: vec![],
        context_files: BTreeMap::new(),
        environment: vec!["METRIXA_PI_API_KEY".into()],
        external_state: None,
        sampling: SamplingProtocol::Unspecified,
        required_capabilities: vec![
            AgentCapability::FileEdits,
            AgentCapability::StructuredEvents,
            AgentCapability::Tokens,
        ],
    };
    let runner = Runner::new(1)?;
    let cancel = Cancellation::default();
    let discovery = adapter::discover(&runner, &project, &profile, temp.path(), &cancel).await?;
    let result=adapter::run(&runner,&project,&profile,"Write exactly verified followed by a newline to answer.txt in the current directory. Then respond done.",temp.path(),&cancel).await?;
    let evidence = serde_json::json!({"discovery":discovery,"execution":result.execution,"metrics":result.metrics,"failure":result.failure,"stdout":result.stdout,"stderr":result.stderr});
    if let Ok(path) = std::env::var("METRIXA_PI_EVIDENCE") {
        let path = PathBuf::from(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, serde_json::to_vec_pretty(&evidence)?)?;
    }
    if let Some(failure) = result.failure {
        return Err(Error::Execution(format!(
            "live Pi verification failed: {failure:?}; {:?}",
            result.execution.diagnostic
        )));
    }
    if fs::read_to_string(temp.path().join("answer.txt"))? != "verified\n" {
        return Err(Error::Execution(
            "Pi did not produce the requested file".into(),
        ));
    }
    println!(
        "PASS: Pi {}; credentialed file edit; final settlement; metrics={}",
        discovery.version.unwrap_or_else(|| "unknown".into()),
        serde_json::to_string(&result.metrics)?
    );
    Ok(())
}
