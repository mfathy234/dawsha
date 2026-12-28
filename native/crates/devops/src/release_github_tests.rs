use super::*;
use crate::cli::Tools;
use crate::remote::GithubRemote;
use crate::transport::{CliCall, CliReply, CliRunner};

struct Failing(&'static str);

impl CliRunner for Failing {
    fn run(&self, _: &CliCall<'_>) -> CliReply {
        CliReply {
            message: self.0.to_owned(),
            ..CliReply::default()
        }
    }
}

fn workflows(answer: &'static str) -> Result<Vec<String>, String> {
    let remote = GithubRemote {
        host: "github.com".into(),
        owner: "owner".into(),
        repo: "repo".into(),
    };
    let runner = Failing(answer);
    GithubProvider::new(remote, "", Tools::new(&runner, None), None).workflow_texts("abc")
}

#[test]
fn only_a_missing_folder_means_no_workflows() {
    assert_eq!(workflows("gh: Not Found (HTTP 404)"), Ok(Vec::new()));
    assert!(workflows("gh: Server Error (HTTP 502)").is_err());
    assert!(workflows("The command timed out.").is_err());
}
