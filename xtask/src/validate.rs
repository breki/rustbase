use crate::helpers::tasks_config;
use rustbase_xtask::validate::{self, Plan};

pub fn validate(check: bool, skip: &[String]) -> Result<(), String> {
    validate::run(
        &tasks_config(),
        Plan {
            check,
            skip,
            ..Plan::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn every_step_hint_resolves_to_a_subcommand() {
        let cli = crate::Cli::command();
        assert!(cli.get_about().is_none());
        let (steps, _) =
            validate::steps(&tasks_config(), Plan::default()).unwrap();
        for step in steps {
            assert!(
                cli.find_subcommand(step.cmd()).is_some(),
                "unknown gate command: {}",
                step.cmd()
            );
        }
    }
}
