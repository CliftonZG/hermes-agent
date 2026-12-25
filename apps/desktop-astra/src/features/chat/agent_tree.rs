//! The agents/devices tree sidebar: a collapsible device -> agent -> chat tree that replaces the
//! flat recency list as the default sidebar.
//!
//! The tree is built each frame from two AppState signals:
//! * `state.connections` (`GET /api/gateway-connections`) gives the devices. A `kind == "local"`
//!   connection (else the registry `primary`, else a synthetic fallback) is the local
//!   "This device" node whose children are the local agents; every other stored connection
//!   appears as a sibling device node.
//! * `state.sidebar` (`GET /api/profiles/sessions/sidebar`) gives the agents and their chats:
//!   agents are the distinct `profile` handles across `recents.sessions`, and each agent's chats
//!   are the `SessionSummary` rows carrying that profile (or all sessions when none is tagged).
//!
//! SCOPE CUT (deferred, see MIGRATION.md): only the local device loads agents and chats. Remote
//! device children are STUBBED with a single placeholder leaf; we do NOT fetch remote sessions.
//! Live per-device connection status is also not shown — the public connections read carries no
//! online flag, so remote devices get a neutral saved/kind badge rather than a fake "CONNECTED".

use std::cell::RefCell;
use std::collections::HashSet;

use astra::prelude::*;
use astra::widgets::ViewNode;

use crate::api::model::{GatewayConnection, GatewayConnections, SessionSummary, SidebarSessions};
use crate::app::AppState;
use crate::design::Theme;
use crate::features::chat::session_list::{row, session_menu};
use crate::ui::{badge, display, icon_btn, node, rgba, status_dot, Tone};

thread_local! {
    /// Default-closed node ids the person has opened. Persists across frames, since the tree is
    /// rebuilt each frame from state. Same pattern as `tool_card::EXPANDED`.
    static EXPANDED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// Default-open node ids (the local device and its agents) the person has collapsed. Tracking
    /// collapses lets the local branch render open as soon as a snapshot arrives — without a
    /// launch-time hook — while still honouring a manual collapse.
    static COLLAPSED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Whether a node's children are shown. `default_open` nodes (local device + agents) start open;
/// all others start closed. A toggle flips the relevant override set.
fn is_expanded(id: &str, default_open: bool) -> bool {
    if default_open {
        COLLAPSED.with(|c| !c.borrow().contains(id))
    } else {
        EXPANDED.with(|e| e.borrow().contains(id))
    }
}

fn toggle(id: &str, default_open: bool) {
    let flip = |set: &RefCell<HashSet<String>>| {
        let mut set = set.borrow_mut();
        if !set.remove(id) {
            set.insert(id.to_owned());
        }
    };
    if default_open {
        COLLAPSED.with(flip);
    } else {
        EXPANDED.with(flip);
    }
}

/// Force a default-closed node open, for the screenshot harness (and tests). Default-open nodes
/// (the local device and its agents) are already expanded.
#[cfg(test)]
pub fn expand_for_screenshot(id: &str) {
    EXPANDED.with(|e| {
        e.borrow_mut().insert(id.to_owned());
    });
}

/// Clear the expand/collapse overrides so a test starts from the default (local branch open,
/// everything else closed). The overrides are a thread_local the harness may share across tests
/// on a reused thread.
#[cfg(test)]
pub fn reset_expansion() {
    EXPANDED.with(|e| e.borrow_mut().clear());
    COLLAPSED.with(|c| c.borrow_mut().clear());
}

/// The default agent label when a device's sessions carry no profile handle.
const DEFAULT_AGENT: &str = "Hermes";

/// A device in the tree: its stable id, display label, glyph, status badge, and the agents under
/// it (empty for a stubbed remote device).
struct DeviceNode {
    id: String,
    label: String,
    glyph: &'static str,
    local: bool,
    /// A neutral saved/kind badge for a remote device; `None` for the local device (it shows an
    /// online dot instead).
    badge: Option<String>,
    agents: Vec<AgentNode>,
}

/// An agent (profile) under a device, and its chats.
struct AgentNode {
    id: String,
    label: String,
    chats: Vec<SessionSummary>,
}

/// Node id of the local/"this device" node, when a connection id anchors it; otherwise `local`.
fn device_id(connection_id: Option<&str>) -> String {
    format!("dev:{}", connection_id.unwrap_or("local"))
}

/// Node id of an agent under a device.
fn agent_id(device: &str, profile: &str) -> String {
    format!("agent:{device}/{profile}")
}

/// Group the sidebar sessions into agents by their `profile` handle, preserving first-seen order.
/// When no row carries a profile, a single default agent holds every session.
fn agents_from_sidebar(device: &str, sidebar: &SidebarSessions) -> Vec<AgentNode> {
    let sessions = &sidebar.recents.sessions;
    let any_profile = sessions.iter().any(|s| s.profile.is_some());
    if !any_profile {
        if sessions.is_empty() {
            return Vec::new();
        }
        return vec![AgentNode {
            id: agent_id(device, DEFAULT_AGENT),
            label: DEFAULT_AGENT.to_owned(),
            chats: sessions.clone(),
        }];
    }
    let mut order: Vec<String> = Vec::new();
    for session in sessions {
        let profile = session
            .profile
            .clone()
            .unwrap_or_else(|| DEFAULT_AGENT.into());
        if !order.contains(&profile) {
            order.push(profile);
        }
    }
    order
        .into_iter()
        .map(|profile| {
            let chats: Vec<SessionSummary> = sessions
                .iter()
                .filter(|s| s.profile.as_deref().unwrap_or(DEFAULT_AGENT) == profile)
                .cloned()
                .collect();
            AgentNode {
                id: agent_id(device, &profile),
                label: profile,
                chats,
            }
        })
        .collect()
}

/// The glyph for a device by its connection kind.
fn device_glyph(kind: &str) -> &'static str {
    match kind {
        "cloud" | "remote" => "globe",
        _ => "cpu",
    }
}

/// A neutral saved/kind badge for a remote device. Live connection status is deferred fidelity:
/// the public connections read carries no online flag, so we never show a fake "CONNECTED".
fn device_badge(connection: &GatewayConnection) -> String {
    match connection.kind.as_str() {
        "cloud" => "Cloud".to_owned(),
        "remote" => "Remote".to_owned(),
        _ => "Saved".to_owned(),
    }
}

/// Build the device -> agent -> chat tree from the two signals. The local device comes first (its
/// agents and chats loaded from the sidebar); every other stored connection follows as a stubbed
/// sibling.
fn build(connections: &GatewayConnections, sidebar: &SidebarSessions) -> Vec<DeviceNode> {
    // "This device" must be the machine the app runs on, so prefer a `kind == "local"` connection
    // and only fall back to the registry `primary` when none exists, else a synthetic node. A
    // cloud/remote primary would otherwise render as "This device" with a globe glyph + online dot
    // and collect the local sidebar chats; anchoring on the local kind keeps the label honest.
    let local = connections
        .connections
        .iter()
        .find(|c| c.kind == "local")
        .or_else(|| {
            connections
                .connections
                .iter()
                .find(|c| connections.is_primary(&c.id))
        });
    let local_conn_id = local.map(|c| c.id.as_str());
    // NOTE: the node id embeds this connection id (`dev:<conn_id>`). Expand/collapse overrides are
    // keyed on it, so if the anchor connection changes between polls a manual collapse resets to
    // the default. Self-healing and rare for the one-local-box case; not worth stable ids here.
    let local_device = device_id(local_conn_id);
    let mut nodes = vec![DeviceNode {
        id: local_device.clone(),
        label: "This device".to_owned(),
        glyph: local.map_or("cpu", |c| device_glyph(&c.kind)),
        local: true,
        badge: None,
        agents: agents_from_sidebar(&local_device, sidebar),
    }];
    // Every other stored connection is a sibling device with stubbed children.
    for connection in &connections.connections {
        if Some(connection.id.as_str()) == local_conn_id {
            continue;
        }
        nodes.push(DeviceNode {
            id: device_id(Some(&connection.id)),
            label: connection.display_label().to_owned(),
            glyph: device_glyph(&connection.kind),
            local: false,
            badge: Some(device_badge(connection)),
            agents: Vec::new(),
        });
    }
    nodes
}

/// A disclosure row (a device or an agent): chevron + type icon + label + optional trailing badge
/// or status, indented by `depth`, toggling its children on click.
#[allow(clippy::too_many_arguments)]
fn disclosure_row(
    id: String,
    label: String,
    type_glyph: &str,
    expanded: bool,
    default_open: bool,
    depth: f32,
    trailing: Option<ViewNode>,
    width: f32,
    th: Theme,
) -> impl View {
    let indent = depth * 16.0;
    let toggle_id = id.clone();
    let mut row = HStack::new(8.0)
        .push(
            icon(
                if expanded {
                    "chevron-down"
                } else {
                    "chevron-right"
                },
                14.0,
            )
            .foreground(rgba(th.c.text_tertiary)),
        )
        .push(icon(type_glyph, 15.0).foreground(rgba(th.c.text_secondary)))
        .push(
            text(label.clone())
                .font_size(th.t.body - 0.5)
                .medium()
                .foreground(rgba(th.c.text))
                .max_lines(1)
                .ellipsis()
                .max_size(width - indent - 80.0, 20.0),
        )
        .push(spacer());
    if let Some(trailing) = trailing {
        row = row.push(trailing);
    }
    node(
        row.align_items(CrossAlign::Center)
            .width(width - indent)
            .height(32.0)
            .pad_logical(indent + 8.0, 0.0, 10.0, 0.0)
            .rounded(th.r.surface)
            .background(rgba(th.c.row_hover.alpha(0.0)))
            .hover_background(rgba(th.c.row_hover))
            .role(SemanticsRoleTag::Button)
            .a11y_label(label)
            .on_click(move || toggle(&toggle_id, default_open)),
    )
}

/// Append the rows for one device (and its expanded agents and chats) to `list`.
#[allow(clippy::too_many_arguments)]
fn push_device(
    mut list: VStack,
    device: &DeviceNode,
    active: Option<&str>,
    menu_for: Option<&str>,
    renaming_for: Option<&str>,
    inner: f32,
    th: Theme,
    state: AppState,
) -> VStack {
    // The local device (and its agents) default to open so the tree shows chats on first render.
    let expanded = is_expanded(&device.id, device.local);
    // The local device shows an online dot + no badge; a remote device shows a neutral badge.
    let trailing: Option<ViewNode> = if device.local {
        Some(node(status_dot(Tone::Good, th)))
    } else {
        device
            .badge
            .as_ref()
            .map(|b| node(badge(b.clone(), Tone::Neutral, th)))
    };
    list = list.push(disclosure_row(
        device.id.clone(),
        device.label.clone(),
        device.glyph,
        expanded,
        device.local,
        0.0,
        trailing,
        inner,
        th,
    ));
    if !expanded {
        return list;
    }
    // A stubbed remote device: no agents loaded, show the placeholder leaf.
    if !device.local && device.agents.is_empty() {
        list = list.push(
            text("Open on this device to load chats")
                .font_size(th.t.meta)
                .foreground(rgba(th.c.text_tertiary))
                .wrap(true)
                .max_size(inner - 48.0, 60.0)
                .pad_logical(32.0, 0.0, 10.0, 6.0),
        );
        return list;
    }
    for agent in &device.agents {
        // Agents under the local device default to open too; under a remote device they default
        // closed (though remote agents are never loaded in this cut).
        let agent_expanded = is_expanded(&agent.id, device.local);
        list = list.push(disclosure_row(
            agent.id.clone(),
            agent.label.clone(),
            "user",
            agent_expanded,
            device.local,
            1.0,
            None,
            inner,
            th,
        ));
        if !agent_expanded {
            continue;
        }
        for chat in &agent.chats {
            // Reuse session_list::row (depth 2 indents the leaf under its agent and adds the
            // message icon) so the open/rename/delete/pin interactions are literally shared.
            list = list.push(row(
                chat,
                active == Some(chat.id.as_str()),
                renaming_for == Some(chat.id.as_str()),
                2.0,
                inner,
                th,
                state,
            ));
            // The context menu drops in under its chat leaf, reusing session_list's menu.
            if menu_for == Some(chat.id.as_str()) {
                list = list.push(session_menu(chat, inner, th, state));
            }
        }
    }
    list
}

#[must_use]
pub fn panel(state: AppState, height: f32, th: Theme) -> impl View {
    let connections = state.connections.get();
    let sidebar = state.sidebar.get();
    let devices = build(&connections, &sidebar);
    let has_chats = devices
        .iter()
        .any(|d| d.agents.iter().any(|a| !a.chats.is_empty()));
    let active = state.active_chat().session.clone();
    let menu_for = state.menu_session.get();
    let renaming_for = state.renaming.get();
    let inner = th.s.panel - 24.0;

    let header = HStack::new(8.0)
        .push(display("Agents", th.t.display_sm, th))
        .push(spacer())
        .push(icon_btn("plus", "Start a new chat", 30.0, th, move || {
            state.new_chat()
        }))
        .align_items(CrossAlign::Center)
        .width(inner);

    let mut list = VStack::new(2.0);
    if !has_chats {
        list = list.push(
            text("Your conversations will appear here.")
                .font_size(th.t.meta)
                .foreground(rgba(th.c.text_tertiary))
                .wrap(true)
                .max_size(inner - 16.0, 200.0)
                .pad_xy(10.0, 8.0),
        );
    }
    for device in &devices {
        list = push_device(
            list,
            device,
            active.as_deref(),
            menu_for.as_deref(),
            renaming_for.as_deref(),
            inner,
            th,
            state,
        );
    }

    let list_height = (height - 90.0).max(80.0);
    VStack::new(12.0)
        .push(header)
        .push(
            scroll_view(inner, list_height, list_height)
                .push(list)
                .scroll_id("chat.agent_tree")
                .background(rgba(th.c.sidebar.alpha(0.0))),
        )
        .width(th.s.panel)
        .height(height)
        .pad_xy(12.0, 18.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::model::SidebarSlice;

    fn sidebar_two_profiles() -> SidebarSessions {
        SidebarSessions {
            recents: SidebarSlice {
                sessions: vec![
                    SessionSummary {
                        id: "s1".into(),
                        title: Some("Daily standup".into()),
                        profile: Some("Hermes".into()),
                        ..SessionSummary::default()
                    },
                    SessionSummary {
                        id: "s2".into(),
                        title: Some("Debug the build".into()),
                        profile: Some("henrybot".into()),
                        ..SessionSummary::default()
                    },
                ],
            },
        }
    }

    #[test]
    fn agents_group_sessions_by_their_profile_handle() {
        let device = "dev:local";
        let agents = agents_from_sidebar(device, &sidebar_two_profiles());
        assert_eq!(agents.len(), 2);
        assert_eq!(agents[0].label, "Hermes");
        assert_eq!(agents[0].chats[0].id, "s1");
        assert_eq!(agents[1].label, "henrybot");
        assert_eq!(agents[1].chats[0].id, "s2");
    }

    #[test]
    fn untagged_sessions_fall_under_one_default_agent() {
        let sidebar = SidebarSessions {
            recents: SidebarSlice {
                sessions: vec![SessionSummary {
                    id: "s1".into(),
                    title: Some("No profile".into()),
                    ..SessionSummary::default()
                }],
            },
        };
        let agents = agents_from_sidebar("dev:local", &sidebar);
        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0].label, DEFAULT_AGENT);
        assert_eq!(agents[0].chats.len(), 1);
    }

    #[test]
    fn a_remote_device_is_a_sibling_with_no_loaded_agents() {
        let connections = GatewayConnections {
            primary: Some("local-1".into()),
            connections: vec![
                GatewayConnection {
                    id: "local-1".into(),
                    label: "My Mac".into(),
                    kind: "local".into(),
                    ..GatewayConnection::default()
                },
                GatewayConnection {
                    id: "remote-1".into(),
                    label: "RTX 5090 PC".into(),
                    kind: "remote".into(),
                    ..GatewayConnection::default()
                },
            ],
            ..GatewayConnections::default()
        };
        let devices = build(&connections, &sidebar_two_profiles());
        assert_eq!(devices.len(), 2);
        assert!(devices[0].local);
        assert_eq!(devices[0].agents.len(), 2);
        assert!(!devices[1].local);
        assert_eq!(devices[1].label, "RTX 5090 PC");
        assert!(devices[1].agents.is_empty());
        assert_eq!(devices[1].badge.as_deref(), Some("Remote"));
    }

    #[test]
    fn a_cloud_primary_does_not_anchor_this_device_over_a_local_connection() {
        // The registry names the cloud connection `primary`, but a separate local-kind connection
        // exists. "This device" must anchor on the local one (cpu glyph, loaded agents), and the
        // cloud primary must appear as a sibling, not as "This device" with a globe.
        let connections = GatewayConnections {
            primary: Some("cloud-1".into()),
            connections: vec![
                GatewayConnection {
                    id: "cloud-1".into(),
                    label: "Hermes Cloud".into(),
                    kind: "cloud".into(),
                    ..GatewayConnection::default()
                },
                GatewayConnection {
                    id: "local-1".into(),
                    label: "My Mac".into(),
                    kind: "local".into(),
                    ..GatewayConnection::default()
                },
            ],
            ..GatewayConnections::default()
        };
        let devices = build(&connections, &sidebar_two_profiles());
        assert_eq!(devices.len(), 2);
        // The local-kind connection anchors "This device" and carries the local agents.
        assert!(devices[0].local);
        assert_eq!(devices[0].id, "dev:local-1");
        assert_eq!(devices[0].glyph, "cpu");
        assert_eq!(devices[0].agents.len(), 2);
        // The cloud primary is a sibling with a globe glyph and a neutral badge, not "This device".
        assert!(!devices[1].local);
        assert_eq!(devices[1].label, "Hermes Cloud");
        assert_eq!(devices[1].glyph, "globe");
        assert_eq!(devices[1].badge.as_deref(), Some("Cloud"));
        assert!(devices[1].agents.is_empty());
    }
}
