use crate::{agents, local_address, servers, start_args, Local, Maker, Model, Server};
use serde_json::json;

fn model(maker: Maker, id: &str, efforts: &[&str]) -> Model {
    Model {
        maker,
        id: id.into(),
        name: id.into(),
        hint: String::new(),
        efforts: efforts.iter().map(|e| e.to_string()).collect(),
        local: None,
    }
}

#[test]
fn codex_lists_only_listed_models_with_good_ids_in_its_order() {
    let text = json!({"models": [
        {"slug": "gpt-b", "display_name": "GPT-B", "visibility": "list", "priority": 2,
         "supported_reasoning_levels": [{"effort": "low"}, {"effort": "high"}]},
        {"slug": "gpt-a", "display_name": "GPT-A", "visibility": "list", "priority": 1},
        {"slug": "hidden", "visibility": "hide", "priority": 0},
        {"slug": "--yolo", "visibility": "list", "priority": 0},
        {"slug": "a & calc", "visibility": "list", "priority": 0},
    ]})
    .to_string();
    let found = agents::codex(&text).unwrap();
    let ids: Vec<_> = found.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["gpt-a", "gpt-b"]);
    assert_eq!(found[1].efforts, ["low", "high"]);
}

#[test]
fn antigravity_levels_become_efforts_of_one_model() {
    let text = "Fetching available models...\n\
                gem-high\tGem (High)\n\
                gem-low\tGem (Low)\n\
                sonnet-4\tSonnet 4 (Thinking)\n\
                -bad\tBad\n";
    let found = agents::antigravity(text);
    assert_eq!(found.len(), 2);
    assert_eq!(
        (found[0].id.as_str(), found[0].name.as_str()),
        ("gem", "Gem")
    );
    assert_eq!(found[0].efforts, ["low", "high"]);
    assert_eq!(found[1].id, "sonnet-4");
    assert!(found[1].efforts.is_empty());
}

#[test]
fn local_servers_leave_out_embedding_models() {
    let lm = json!({"data": [
        {"id": "qwen/coder", "type": "llm", "state": "loaded",
         "max_context_length": 65536, "loaded_context_length": 4096},
        {"id": "nomic", "type": "embeddings"},
    ]});
    let found = servers::lm_studio(&lm, "http://127.0.0.1:1234").unwrap();
    assert_eq!(found.len(), 1);
    let local = found[0].local.as_ref().unwrap();
    assert_eq!((local.loaded, local.largest), (Some(4096), Some(65536)));

    let tags = json!({"models": [{"name": "llama:8b"}, {"name": "nomic-embed-text"}]});
    let found = servers::ollama_models(&tags, &json!({}), "http://127.0.0.1:11434", |_| None);
    assert_eq!(found.unwrap().len(), 1);
}

#[test]
fn only_this_pc_is_an_address() {
    for good in [
        "http://127.0.0.1:1234",
        "https://localhost/",
        "http://[::1]:9",
    ] {
        assert!(local_address(good).is_ok(), "{good}");
    }
    for bad in [
        "http://192.168.1.5:1234",
        "http://127.0.0.1.example.com",
        "http://localhost@example.com",
        "http://localhost:1234@example.com",
        "http://127.0.0.1:1234/v1",
        "ftp://127.0.0.1",
        "127.0.0.1:1234",
    ] {
        assert!(local_address(bad).is_err(), "{bad}");
    }
}

#[test]
fn each_maker_is_started_its_own_way() {
    let claude = model(Maker::Claude, "opus", &[]);
    assert_eq!(
        start_args(&claude, Some("high"), Some("abc")),
        ["--model", "opus", "--effort", "high", "--resume", "abc"]
    );
    let codex = model(Maker::Codex, "gpt-a", &[]);
    assert_eq!(
        start_args(&codex, Some("low"), Some("abc")),
        [
            "resume",
            "abc",
            "-m",
            "gpt-a",
            "-c",
            "model_reasoning_effort=low"
        ]
    );
    let agy = model(Maker::Antigravity, "gem", &["low", "high"]);
    assert_eq!(
        start_args(&agy, Some("high"), Some("abc")),
        ["--model", "gem-high", "--conversation", "abc"]
    );
    let mut local = model(Maker::Local, "qwen", &[]);
    local.local = Some(Local {
        server: Server::LmStudio,
        address: "http://127.0.0.1:1234".into(),
        loaded: Some(40_000),
        largest: None,
    });
    assert_eq!(
        start_args(&local, None, None).join(" "),
        "-m qwen -c model_provider=dawsha_local -c model_providers.dawsha_local.name=Local \
         -c model_providers.dawsha_local.base_url=http://127.0.0.1:1234/v1 \
         -c model_providers.dawsha_local.wire_api=responses -c model_context_window=40000"
    );
}

#[test]
fn a_local_file_name_reads_as_words() {
    assert_eq!(crate::agents::local_name("gemma-4-12b-it"), "Gemma 4 12B");
    assert_eq!(
        crate::agents::local_name("qwen/qwen3-coder:30b"),
        "Qwen3 Coder 30B"
    );
}
