//! The lifecycle points a hook may be attached to, split from [`super::resolve`].

/// The lifecycle points a hook may be attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    /// Before a tool call. The hook's exit code is a decision: 2 blocks.
    PreToolUse,
    /// After a tool call. The hook observes; it cannot change the outcome.
    PostToolUse,
    /// When the agent finishes a turn. The hook observes.
    Stop,
    /// Once, when an interactive session or a job root starts. The hook
    /// observes; its stdout is offered to the model as context.
    SessionStart,
    /// When the session or job root ends, normal or cancelled. The hook
    /// observes; it decides nothing.
    SessionEnd,
    /// When a call would ask the operator. Exit 2 denies the call; exit 0
    /// falls through to the normal ask. It can only narrow.
    PermissionRequest,
}

impl HookEvent {
    /// The name the event carries in the hook's own input, and in a refusal.
    /// It is the spelling the config table uses, so the three names a user
    /// writes, reads in a diagnostic, and matches on in a script are one set.
    pub const fn as_str(self) -> &'static str {
        match self {
            HookEvent::PreToolUse => "pre_tool_use",
            HookEvent::PostToolUse => "post_tool_use",
            HookEvent::Stop => "stop",
            HookEvent::SessionStart => "session_start",
            HookEvent::SessionEnd => "session_end",
            HookEvent::PermissionRequest => "permission_request",
        }
    }

    /// The name this event's input carries, in the `hook_event_name` field.
    /// The config spelling and the wire spelling differ in case only, and the
    /// wire one is the capitalized form a hook script reads.
    pub const fn wire_name(self) -> &'static str {
        match self {
            HookEvent::PreToolUse => "PreToolUse",
            HookEvent::PostToolUse => "PostToolUse",
            HookEvent::Stop => "Stop",
            HookEvent::SessionStart => "SessionStart",
            HookEvent::SessionEnd => "SessionEnd",
            HookEvent::PermissionRequest => "PermissionRequest",
        }
    }

    /// Every event, in the order the table declares them.
    pub const ALL: [HookEvent; 6] = [
        HookEvent::PreToolUse,
        HookEvent::PostToolUse,
        HookEvent::Stop,
        HookEvent::SessionStart,
        HookEvent::SessionEnd,
        HookEvent::PermissionRequest,
    ];
}
