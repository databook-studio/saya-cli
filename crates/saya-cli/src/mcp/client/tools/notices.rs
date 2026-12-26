//! What a terminal says about the servers of a run: once for each, before the
//! turn it matters to. A host reads the same from [`McpTools::status`] and says
//! it in its own words.

use super::McpTools;
use super::status::one_line;
use crate::mcp::client::roster::{News, State};

impl McpTools {
    /// The lines nobody has been told yet.
    pub(crate) fn notices(&self) -> Vec<String> {
        self.roster.news().iter().flat_map(lines).collect()
    }
}

fn lines(news: &News) -> Vec<String> {
    let name = &news.row.name;
    match &news.row.state {
        State::Starting => vec![format!(
            "MCP server {name:?} is still starting. Its tools can be used from the first \
             message you send once it is ready."
        )],
        State::Ready(server) => {
            let count = server.tools().len();
            let tools = if count == 1 { "tool" } else { "tools" };
            let ready = format!("MCP server {name:?} is ready: {count} {tools}.");
            let drops = (server.drops().iter())
                .map(|why| format!("MCP server {name:?}: {}", one_line(name, why)));
            (news.was_starting.then_some(ready).into_iter())
                .chain(drops)
                .collect()
        }
        State::Failed(why) => {
            let said = one_line(name, &why.words);
            let next = if why.timed_out {
                format!(". Test it with `saya mcp test {name}`.")
            } else {
                String::new()
            };
            vec![format!("MCP server {name:?} did not start: {said}{next}")]
        }
    }
}
