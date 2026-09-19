//! Shared core-identity materialization used by both harness mappers
//! (`claude::mapper`, `opencode::mapper`). Each mapper keeps its own native
//! route/correlation state private; this module only holds the
//! harness-neutral core identity a mapper resolves for a `SessionKey`
//! (design §7.1/§7.2) and the pure conversion from a generic
//! `PublicationOutput` to the crate's `SessionEvent` boundary. Moving this
//! out of each mapper crosses no module CONTRACT boundary: each mapper's
//! DOES NOT clause rules out *publishing* to the dashboard core, not
//! materializing a value.

use std::collections::HashMap;

use crate::adapter::SessionEvent;
use crate::session_state::events::SessionKey;
use crate::session_state::publication::PublicationOutput;
use crate::snapshot::{ProjectId, SessionId, SessionSnapshot};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionIdentity {
    pub(crate) session_id: SessionId,
    pub(crate) parent_id: Option<SessionId>,
    pub(crate) project_id: ProjectId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IdentityError {
    UnknownKey,
}

pub(crate) fn materialize_publication(
    identities: &HashMap<SessionKey, SessionIdentity>,
    output: &PublicationOutput,
) -> Result<SessionEvent, IdentityError> {
    match output {
        PublicationOutput::Snapshot {
            target,
            projection,
            freshness_at,
        } => {
            let identity = identities.get(target).ok_or(IdentityError::UnknownKey)?;
            Ok(SessionEvent::Snapshot(Box::new(SessionSnapshot {
                session_id: identity.session_id.clone(),
                project_id: identity.project_id.clone(),
                parent_id: identity.parent_id.clone(),
                observation: projection.observation,
                attention: projection.attention,
                current_action: projection.current_action.clone(),
                wire_title: projection.wire_title.clone(),
                model: projection.model.clone(),
                usage: projection.usage,
                final_assistant_text: projection.final_assistant_text.clone(),
                last_user_prompt: projection.last_user_prompt.clone(),
                files_touched: projection.files_touched.clone(),
                recent_actions: projection.recent_actions.clone(),
                created_at: projection.created_at,
                last_updated: *freshness_at,
            })))
        }
        PublicationOutput::Gone { target } => {
            let identity = identities.get(target).ok_or(IdentityError::UnknownKey)?;
            Ok(SessionEvent::Gone(identity.session_id.clone()))
        }
    }
}
