//! Mode 3: Advanced Multi-Step AI Voice Computer Use with minimal local RAG,
//! shell-free allowlisted Win32 execution, and mandatory confirmation for destructive actions.

pub mod apps;
pub mod executor;
pub mod files;
pub mod planner;
pub mod rag;
pub mod schema;
pub mod uia;
pub mod writing;

use serde::Serialize;

use executor::{ExecutionContext, StepObservation};
use schema::{action_label, first_gate_index, ControlAction, ControlPlan};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingControlPlan {
    pub summary: String,
    pub step_labels: Vec<String>,
    pub executed_count: usize,
    #[serde(skip)]
    pub remaining_steps: Vec<ControlAction>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlOutcome {
    pub summary: String,
    pub executed_steps: usize,
    pub pending: Option<PendingControlPlan>,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct StepFailure {
    pub executed_count: usize,
    pub completed_labels: Vec<String>,
    pub failed_label: String,
    pub error: String,
}

pub struct TurnExecOutcome {
    pub executed_steps: usize,
    pub observations: Vec<StepObservation>,
    pub pending: Option<PendingControlPlan>,
}

/// Runs a single ReAct agent turn's validated steps sequentially using a persistent
/// `ExecutionContext` so cross-turn window awareness stays intact.
/// Pauses immediately before any Tier 2 action requiring user confirmation.
pub fn run_turn_steps(
    summary: &str,
    steps: &[ControlAction],
    ctx: &mut ExecutionContext,
    session_is_current: impl Fn() -> bool,
) -> TurnExecOutcome {
    let gate_at = first_gate_index(steps);
    let mut observations = Vec::with_capacity(steps.len());
    let mut executed = 0usize;
    for (idx, step) in steps.iter().enumerate() {
        if !session_is_current() {
            break;
        }
        if gate_at == Some(idx) {
            let remaining = steps[idx..].to_vec();
            let labels = remaining.iter().map(action_label).collect::<Vec<_>>();
            return TurnExecOutcome {
                executed_steps: executed,
                observations,
                pending: Some(PendingControlPlan {
                    summary: summary.to_string(),
                    step_labels: labels,
                    executed_count: executed,
                    remaining_steps: remaining,
                }),
            };
        }
        let obs = executor::execute_action_observed(step, ctx);
        let ok = obs.ok;
        observations.push(obs);
        if ok {
            executed += 1;
        } else {
            // Pause remaining steps in this turn so the next AI turn sees the real error and adapts.
            break;
        }
    }
    TurnExecOutcome {
        executed_steps: executed,
        observations,
        pending: None,
    }
}

pub fn format_observations(obs: &[StepObservation]) -> String {
    obs.iter()
        .map(|o| {
            let tag = if o.ok { "OK" } else { "ERR" };
            let detail = rag::redact_observation(&o.detail, 900);
            format!("[{tag}] {}: {detail}", o.label)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Executes validated benign steps sequentially and pauses BEFORE the first Tier 2 step
/// requiring explicit user confirmation (never auto-runs power/lock/close/destructive combos).
/// Returns partial progress on failure so adaptive replanning never repeats completed subtasks.
pub fn run_steps_tracked(
    summary: &str,
    steps: &[ControlAction],
) -> Result<ControlOutcome, StepFailure> {
    let gate_at = first_gate_index(steps);
    let mut completed_labels = Vec::new();
    let mut ctx = executor::ExecutionContext::default();
    for (idx, step) in steps.iter().enumerate() {
        if gate_at == Some(idx) {
            let remaining = steps[idx..].to_vec();
            let labels = remaining.iter().map(action_label).collect::<Vec<_>>();
            return Ok(ControlOutcome {
                summary: summary.to_string(),
                executed_steps: completed_labels.len(),
                message: format!("Confirm required: {}", labels[0]),
                pending: Some(PendingControlPlan {
                    summary: summary.to_string(),
                    step_labels: labels,
                    executed_count: completed_labels.len(),
                    remaining_steps: remaining,
                }),
            });
        }
        let label = action_label(step);
        if let Err(err) = executor::execute_action_with_ctx(step, &mut ctx) {
            return Err(StepFailure {
                executed_count: completed_labels.len(),
                completed_labels,
                failed_label: label,
                error: err,
            });
        }
        completed_labels.push(label);
    }
    let executed = completed_labels.len();
    let msg = if executed == 1 {
        steps
            .first()
            .map(action_label)
            .unwrap_or_else(|| "Done".to_string())
    } else {
        format!("{executed} steps done")
    };
    Ok(ControlOutcome {
        summary: summary.to_string(),
        executed_steps: executed,
        pending: None,
        message: msg,
    })
}

pub fn run_steps_until_gate(
    summary: &str,
    steps: &[ControlAction],
) -> Result<ControlOutcome, String> {
    run_steps_tracked(summary, steps).map_err(|f| f.error)
}

/// Executes explicitly user-confirmed remaining steps (still strictly validated & shell-free).
pub fn run_confirmed_steps(
    plan: &PendingControlPlan,
    session: u64,
) -> Result<ControlOutcome, String> {
    let mut executed = 0usize;
    let mut ctx = executor::ExecutionContext::default();
    for step in &plan.remaining_steps {
        if crate::auth::control_session() != Some(session) {
            return Err("Control session ended.".into());
        }
        let clean = schema::validate_action(step)?;
        executor::execute_action_with_ctx(&clean, &mut ctx)?;
        executed += 1;
    }
    Ok(ControlOutcome {
        summary: plan.summary.clone(),
        executed_steps: executed,
        pending: None,
        message: if executed == 1 {
            plan.step_labels
                .first()
                .cloned()
                .unwrap_or_else(|| "Done".to_string())
        } else {
            format!("{executed} confirmed steps done")
        },
    })
}

pub fn needs_open_windows(command_text: &str) -> bool {
    rag::mentions_windows(command_text)
}

pub fn list_open_windows_if_needed(command_text: &str) -> Vec<String> {
    if needs_open_windows(command_text) {
        executor::list_open_window_titles()
    } else {
        Vec::new()
    }
}

pub fn validate_plan(plan: ControlPlan) -> Result<ControlPlan, String> {
    schema::validate_plan(plan)
}
