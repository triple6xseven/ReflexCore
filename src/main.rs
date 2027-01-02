#[cfg(windows)]
mod dev_context;
#[cfg(windows)]
mod observer;
#[cfg(windows)]
mod window_diff;
#[cfg(windows)]
mod uia_explorer;
#[cfg(windows)]
mod uia_actions;
#[cfg(windows)]
mod privacy;
#[cfg(windows)]
mod flow;
#[cfg(windows)]
mod task_integrity;
#[cfg(windows)]
mod agent;
#[cfg(windows)]
mod learning;
mod skill_transfer;
#[cfg(windows)]
mod neural_runtime;
#[cfg(windows)]
mod transfer_lab;
#[cfg(windows)]
mod skill_registry;
#[cfg(windows)]
mod unified;
#[cfg(windows)]
mod citadel_bridge;
#[cfg(windows)]
mod cs16;
#[cfg(windows)]
mod cs16_benchmark;
#[cfg(windows)]
mod cs16_demo;
#[cfg(windows)]
mod cs16_probe;
#[cfg(windows)]
mod cs16_practice;
#[cfg(windows)]
mod cs16_route;
#[cfg(windows)]
mod vision;

#[cfg(windows)]
mod handoff;
#[cfg(windows)]
mod file_intelligence;
#[cfg(windows)]
mod local_files;
#[cfg(windows)]
mod local_dpapi;
#[cfg(windows)]
mod batch;
#[cfg(windows)]
mod chrome_heading;
#[cfg(windows)]
mod browser_media;
#[cfg(windows)]
mod studio_text_wire;
mod legacy_demo;

use std::env;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn print_help() {
    #[cfg(windows)]
    println!("world plan [matching|mismatching|empty|unreadable|lifecycle] [confirm-expected|derive-copy]");
    println!("cognitive route [profile] [goal] [--refresh]");
    println!("cognitive focused <case> --model <local-model> [--refresh] [--async-controller] [--profile matching|conflict|capability] [--execute-owned-copy]");
    println!("cognitive focused example-copy --deterministic-copy");
    println!("cognitive focused --reviewed-fields  Local field suggestion from one bounded Studio request on stdin");
    println!("world track | world reconcile [matching|mismatching|empty|unrecognized|unreadable] | world observe [empty|matching|mismatching]");
    println!("learning admission <inspect|review|revoke|reuse> | learning sdk | learning memory");
    println!("learning replay (owned desktop qualification capabilities)");
    println!("learning discover (fixture descriptor on stdin) | learning qualify (candidate on stdin) | learning registry | learning models | learning experiment | learning transfer-lab [replay] | learning transfer-progress | learning transfer-selective | learning transfer-risk | learning transfer-acquisition | learning validate <checkpoint-id>");
    println!("learning transfer <contract|benchmark|fixture-corpus|validate-corpus|fit|inspect-capsule|run-fixture|inspect-gamex>  Isolated skill transfer fixtures");
    #[cfg(windows)]
    println!("learning bind <skill-id> <version> <winforms|notepad> <foreground|background>");
    println!(
        r#"
REFLEXCORE

COMMANDS:

  legacy-demo <command>  Run the legacy desktop simulator

  new <goal>       Create demo task
  step             Execute one step
  run              Execute remaining steps
  status           Print persistent state as JSON
  skills           List registered skills
  mode <name>      reflex | focused | deep | auto
  reset            Reset task and simulated world
  diff             Compare windows with saved snapshot
  uia [title]      Explore Windows UI Automation tree
  act <window>     Inspect / act on a UI element (dry-run by default)
  flow <command>   Validate/run local UI automation scenarios
  agent <command>  Plan and run verified goal skills
  files <command>  Index and search an explicitly selected local folder (JSON stdin)
  files delta      Save, compare or forget a named metadata checkpoint (JSON stdin)
  browser save-png  Save one approved PNG, JPEG or static WebP (Windows, JSON stdin)
  browser media-thumbnail  Preview a retained verified download by exact queue selection (Windows, JSON stdin)
  browser queue-png | media-status | media-priority | cancel-media | recover-png | pause-media | resume-media | stop-media | run-media | auto-enable | auto-filters | auto-update | auto-disable
  browser media-rank  (local model, selected verified image receipts only)
  browser media-rank-session  (bounded Studio pipe, same receipt checks)
  browser media-forget-vectors  Clear the verified per-user image vector cache only (Windows)
  handoff <folder> <checklist.json> <new-report.json>  Verify a handoff folder
  batch webp-png    Preview or convert a selected static WebP into a new PNG (Windows, JSON stdin)
  shelf inspect     Recheck a verified Batch PNG reference for one run (Windows, JSON stdin)
  shelf inventory   Manage private task collections and recheck file references (Windows, JSON stdin)
  unified <command>  Bounded CS16 goal coordinator (no SendInput)
  cs16 <command>   Inspect Counter-Strike 1.6 telemetry and benchmark offline rounds
  citadel-bridge serve  JSONL Rust Goal Agent for Citadel
  help             Show commands

EXAMPLE:

  reflexcore new "Enable dark mode"
  reflexcore step
  reflexcore run
  reflexcore status

The new, step, run, status, skills, mode and reset commands are legacy-demo aliases.
"#
    );
}

// ==========================================
// ENTRY POINT
// ==========================================

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    #[cfg(windows)]
    if let [area, operation] = args.as_slice() {
        if area == "vision" && operation == "sector-change" {
            return vision::sectors::run();
        }
        if area == "batch" && operation == "webp-png" {
            return batch::run();
        }
        if area == "shelf" && operation == "inspect" {
            return batch::shelf::run();
        }
        if area == "shelf" && operation == "inventory" {
            return batch::shelf::inventory::run();
        }
        if area == "browser" {
            return browser_media::command(operation);
        }
    }
    #[cfg(windows)]
    if args.first().is_some_and(|argument| argument.starts_with("chrome-extension://")) {
        return chrome_heading::run(&args);
    }

    let command = args
        .first()
        .map(String::as_str)
        .unwrap_or("help");

    #[cfg(windows)]
    if command == "neural-campaign" {
        return match &args[1..] {
            [op] if op == "recover-owned" => neural_runtime::campaign::recover(),
            [status] if status == "status" => neural_runtime::campaign::status(),
            [op, client, model] if op == "shared-pipe" => neural_runtime::campaign::shared_pipe(client, model),
            [op, model] if op == "console-pipe" => neural_runtime::campaign::console::console_pipe(model),
            [op, ticket] if op == "recover-provider" => neural_runtime::campaign::console::recover(ticket),
            [op, case] if op == "inspect-cpu" => neural_runtime::llama::inspect(case),
            [action, freeze, evidence] if action == "evaluate" => {
                neural_runtime::evaluation::report(freeze, evidence)
            }
            [action, final_freeze, validation, receipts, transfer, case, arm] if action == "check-final" =>
                neural_runtime::evaluation::inspect_admission(final_freeze, validation, receipts, transfer, case, arm),
            _ => Err("expected neural-campaign status, recover-owned, recover-provider TICKET, inspect-cpu, evaluate or check-final".into()),
        };
    }
    #[cfg(windows)]
    if command == "dev-context" { return dev_context::run(&args[1..]); }
    #[cfg(windows)]
    if command == "files" { return file_intelligence::run(&args[1..]); }
    #[cfg(windows)]
    if command == "handoff" { return handoff::run(&args[1..]); }
    #[cfg(windows)]
    if command == "world" { return flow::world::run(&args[1..]); }
    #[cfg(windows)]
    if command == "cognitive" { return flow::world::cognitive(&args[1..]); }
    if command == "learning" && args.get(1).is_some_and(|s| s == "transfer") {
        return skill_transfer::run(&args[2..]);
    }
    #[cfg(windows)]
    if command == "learning" {
        return learning::run(&args[1..]);
    }

    // Unified game coordination is a bounded, versioned CLI/stdio IPC.
    // It does not need access to the legacy demo state file.
    #[cfg(windows)]
    if command == "unified" {
        return unified::run(&args[1..]);
    }

    #[cfg(windows)]
    if command == "citadel-bridge" {
        return citadel_bridge::run(&args[1..]);
    }

    #[cfg(windows)]
    if command == "cs16" {
        return cs16::run(&args[1..]);
    }

    if command == "legacy-demo" {
        return legacy_demo::run(&args[1..]);
    }
    if matches!(command, "new" | "step" | "run" | "status" | "skills" | "mode" | "reset") {
        return legacy_demo::run(&args);
    }

    match command {
        #[cfg(windows)]
        "agent" => {
            agent::run(&args[1..])?;
        }

        #[cfg(windows)]
        "flow" => {
            flow::run(&args[1..])?;
        }

        #[cfg(windows)]
        "act" => {
            uia_actions::run(&args[1..])?;
        }

        #[cfg(windows)]
        "uia-act-worker" => {
            uia_actions::run_worker(&args[1..])?;
        }

        #[cfg(windows)]
        "uia-session-worker" => uia_actions::session::worker(&args[1..])?,

        #[cfg(windows)]
        "uia" => {
            uia_explorer::run(&args[1..])?;
        }

        #[cfg(windows)]
        "uia-worker" => {
            uia_explorer::run_worker(&args[1..])?;
        }

        #[cfg(windows)]
        "diff" => {
            window_diff::run()?;
        }
        #[cfg(windows)]
        "windows" => {
            observer::show(None, false)?;
        }

        #[cfg(windows)]
        "find-window" => {
            let query = args.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
            if query.trim().is_empty() {
                return Err("Specify a window title".into());
            }
            observer::show(Some(&query), false)?;
        }

        #[cfg(windows)]
        "snapshot" => {
            observer::show(None, true)?;
        }
        "help" | "--help" => print_help(),

        _ => {
            print_help();
            return Err("Unknown command".into());
        }
    }

    Ok(())
}
