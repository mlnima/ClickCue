use crate::{
    agent::Recorded, agent_session::Session, choices::Grid, jobs::Cancel, settings::Settings,
    state::Shared, storage,
};
use anyhow::{Result, ensure};

pub fn run(state: &Shared, settings: Settings, token: &Cancel) -> Result<()> {
    let record: Recorded = storage::load(&state.root.join("decisions.json"))?;
    ensure!(
        Some(&record.scope) == settings.scope.as_ref(),
        "Select the original task area to replay"
    );
    ensure!(
        !record.ops.is_empty() && record.ops.len() <= 1000,
        "Invalid decision recording"
    );
    let mut session = Session::open(state, &settings, token)?;
    #[cfg(windows)]
    crate::fullscreen_win::prepare(&record.scope, state, token, false)?;
    for op in record.ops {
        token.check()?;
        let obs = session.observe(Grid::default(), false, token)?;
        session.act(&op, &obs, token)?;
        state
            .jobs
            .record_action(&crate::activity::operation_label(&op));
        state.jobs.status.lock().count += 1;
        crate::scoped_keyboard::delay(token, settings.action_delay_ms)?;
    }
    Ok(())
}
