//! Workspace trust: an entry of the user settings (workspace id + canonical root) makes a
//! workspace trusted; "don't run scripts" lasts for the open session only. Nothing in the
//! workspace files counts.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_model::{
    Collection, Id, Item, McpTransport, RequestKind, ScriptCensus, Scripts, SendContext,
    TrustDecision, TrustOrigin, TrustState, TrustedWorkspace, UntrustedScripts, UserSettings,
    Workspace, WorkspaceTrust,
};

use crate::chain::{self, Plan};
use crate::drafts::current;
use crate::vars::ancestry_of;
use crate::{Engine, EngineError, Session, path_str};

/// Non-empty script blocks a send of `id` runs: those of each request the chain sends
/// and of `id`, with their folders and collection.
pub(crate) fn chain_blocks(s: &Session, plan: &Plan, id: Id) -> Result<u32, EngineError> {
    let mut blocks = 0;
    for node in plan.sends.iter().map(|(d, _)| *d).chain([id]) {
        let anc = ancestry_of(s, node).ok_or(EngineError::NotFound(node))?;
        blocks += (anc.folders.iter().map(|f| &f.scripts))
            .chain([&anc.collection.scripts, &current(s, node)?.request.scripts])
            .map(Scripts::block_count)
            .sum::<u32>();
    }
    Ok(blocks)
}

/// What a send does with the scripts of its chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptGate {
    Run,
    /// The chain had no script when the gate was taken: scripts that show up later
    /// (a reload, an edit) do not run, as nobody was asked about them.
    None,
    /// Send without scripts; `count` blocks are skipped.
    Skip {
        count: u32,
    },
}

impl Engine {
    /// Trust state, script census and origin of the open workspace.
    pub async fn workspace_trust(&self) -> Result<WorkspaceTrust, EngineError> {
        let s = self.session().await?;
        Ok(self.trust_of(&s))
    }

    /// `Trust` records the workspace in the user settings (one entry per id + root, its
    /// time refreshed), `Revoke` removes that entry, `Deny` holds for this session only.
    pub async fn set_workspace_trust(
        &self,
        decision: TrustDecision,
    ) -> Result<WorkspaceTrust, EngineError> {
        let mut s = self.session().await?;
        match decision {
            TrustDecision::Trust => {
                self.trust(&s)?;
                s.trust_denied = false;
            }
            TrustDecision::Revoke => {
                self.untrust(&s)?;
                s.trust_denied = false;
            }
            TrustDecision::Deny => s.trust_denied = true,
        }
        Ok(self.trust_of(&s))
    }

    /// `Ok` only when the open workspace is trusted; Unknown and Denied are
    /// `workspace.trust_required`, whatever a send would do with its scripts.
    pub async fn trusted_gate(&self) -> Result<(), EngineError> {
        let s = self.session().await?;
        match self.state_of(&s) {
            TrustState::Trusted => Ok(()),
            TrustState::Unknown | TrustState::Denied => Err(EngineError::TrustRequired {
                census: census(&s.workspace),
                origin: origin(&s.root),
                name: s.workspace.name.clone(),
            }),
        }
    }

    /// What a send of `id` with `ctx` would do about trust, without sending:
    /// `workspace.trust_required` when it would ask, else `Ok`.
    pub async fn check_send_trust(&self, id: Id, ctx: &SendContext) -> Result<(), EngineError> {
        let files = self.send_files().await?;
        let s = self.session().await?;
        let plan = chain::plan(&s, id, ctx, &files)?;
        let blocks = chain_blocks(&s, &plan, id)?;
        self.gate(&s, blocks, ctx.untrusted_scripts).map(|_| ())
    }

    /// For each root: whether its canonical path is the root of a trusted workspace (a
    /// root that does not resolve is not).
    pub fn trusted_roots(&self, roots: &[String]) -> Vec<bool> {
        let settings = self.user_settings();
        roots
            .iter()
            .map(|r| {
                std::fs::canonicalize(r).is_ok_and(|c| {
                    let c = path_str(&c);
                    settings.trusted_workspaces.iter().any(|t| t.root == c)
                })
            })
            .collect()
    }

    /// Whether the scripts of a send chain with `chain_blocks` non-empty blocks run:
    /// a chain without scripts has nothing to run, a trusted workspace runs; otherwise
    /// `mode` decides, `Ask` on a workspace not yet answered failing with
    /// `workspace.trust_required`.
    pub(crate) fn gate(
        &self,
        s: &Session,
        chain_blocks: u32,
        mode: UntrustedScripts,
    ) -> Result<ScriptGate, EngineError> {
        if chain_blocks == 0 {
            return Ok(ScriptGate::None);
        }
        let skip = Ok(ScriptGate::Skip {
            count: chain_blocks,
        });
        match (self.state_of(s), mode) {
            (TrustState::Trusted, _) | (_, UntrustedScripts::Run) => Ok(ScriptGate::Run),
            (TrustState::Denied, _) | (_, UntrustedScripts::Skip) => skip,
            (TrustState::Unknown, UntrustedScripts::Ask) => Err(EngineError::TrustRequired {
                census: census(&s.workspace),
                origin: origin(&s.root),
                name: s.workspace.name.clone(),
            }),
        }
    }

    /// Whether a local MCP command may start: in a trusted workspace or with `Run`;
    /// otherwise (`Ask` or `Skip`) `workspace.trust_required`, as nothing is started
    /// unasked.
    pub(crate) fn command_gate(
        &self,
        s: &Session,
        mode: UntrustedScripts,
    ) -> Result<(), EngineError> {
        match (self.state_of(s), mode) {
            (TrustState::Trusted, _) | (_, UntrustedScripts::Run) => Ok(()),
            _ => Err(EngineError::TrustRequired {
                census: census(&s.workspace),
                origin: origin(&s.root),
                name: s.workspace.name.clone(),
            }),
        }
    }

    /// Records the open workspace as trusted, replacing an entry for the same id + root.
    pub(crate) fn trust(&self, s: &Session) -> Result<(), EngineError> {
        let (id, root) = (s.workspace.id, path_str(&s.root));
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        self.shared.edit_recent(|u| {
            u.trusted_workspaces
                .retain(|t| t.id != id || t.root != root);
            u.trusted_workspaces.push(TrustedWorkspace {
                id,
                root,
                trusted_unix_ms: now,
            });
        })?;
        Ok(())
    }

    /// Removes the trust entry of the open workspace, if any.
    pub(crate) fn untrust(&self, s: &Session) -> Result<(), EngineError> {
        if !is_trusted(&self.user_settings(), s) {
            return Ok(());
        }
        let (id, root) = (s.workspace.id, path_str(&s.root));
        self.shared.edit_recent(|u| {
            u.trusted_workspaces
                .retain(|t| t.id != id || t.root != root)
        })?;
        Ok(())
    }

    fn state_of(&self, s: &Session) -> TrustState {
        if is_trusted(&self.user_settings(), s) {
            TrustState::Trusted
        } else if s.trust_denied {
            TrustState::Denied
        } else {
            TrustState::Unknown
        }
    }

    fn trust_of(&self, s: &Session) -> WorkspaceTrust {
        WorkspaceTrust {
            state: self.state_of(s),
            census: census(&s.workspace),
            origin: origin(&s.root),
        }
    }
}

fn is_trusted(settings: &UserSettings, s: &Session) -> bool {
    let root = path_str(&s.root);
    settings
        .trusted_workspaces
        .iter()
        .any(|t| t.id == s.workspace.id && t.root == root)
}

fn origin(root: &Path) -> TrustOrigin {
    if root.join(".git").exists() {
        TrustOrigin::Git
    } else {
        TrustOrigin::Folder
    }
}

/// Script blocks of the whole workspace, and where they live.
pub(crate) fn census(ws: &Workspace) -> ScriptCensus {
    census_of(&ws.collections)
}

/// Script blocks of `collections`, and where they live; local MCP commands (stdio
/// transports of `mcp` requests) counted apart.
pub(crate) fn census_of(collections: &[Collection]) -> ScriptCensus {
    fn walk(items: &[Item], c: &mut ScriptCensus) {
        for item in items {
            let (n, folder) = match item {
                Item::Folder(f) => {
                    walk(&f.items, c);
                    (f.scripts.block_count(), true)
                }
                Item::Request(r) => {
                    // A block kept from an earlier kind starts nothing.
                    let stdio = r.kind == RequestKind::Mcp
                        && (r.mcp.as_ref())
                            .is_some_and(|m| matches!(m.transport, McpTransport::Stdio { .. }));
                    c.commands += u32::from(stdio);
                    (r.scripts.block_count(), false)
                }
            };
            c.total += n;
            if n > 0 {
                if folder {
                    c.folders += 1;
                } else {
                    c.requests += 1;
                }
            }
        }
    }
    let mut c = ScriptCensus::default();
    for col in collections {
        let n = col.scripts.block_count();
        c.total += n;
        c.collection |= n > 0;
        walk(&col.items, &mut c);
    }
    c
}
