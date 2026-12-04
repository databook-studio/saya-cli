impl RunTools {
    /// Composes the members into the one executor. Every surface that
    /// advertises a harness tool dispatches through this constructor — there
    /// is no second assembly path.
    pub(crate) fn compose(database: Arc<DatabaseTools>, fetch: Option<Arc<FetchTools>>) -> Self {
        Self {
            database,
            fetch,
            tasks: None,
            tools: saya_config::ResolvedTools::default(),
        }
    }

    /// Narrows this composite to the `[tools] allow` list its surface
    /// resolved. The list only ever removes members: a name it holds that the
    /// surface never composed stays refused, exactly as before.
    pub(crate) fn with_tools(mut self, tools: saya_config::ResolvedTools) -> Self {
        self.tools = tools;
        self
    }

    /// Whether this surface may dispatch `name` at all. The same predicate
    /// [`super::narrow`] filtered the advertisement by; the shell wrappers
    /// around this composite ask it before routing a `shell` call, which they
    /// serve themselves.
    pub(crate) fn admits(&self, name: &str) -> bool {
        super::admits(&self.tools, name)
    }
}
