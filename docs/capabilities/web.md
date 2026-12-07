# Web

Saya can fetch a page and search the web. Both are on-demand tools: they are advertised only when the request calls for them.

## Fetching a web page

The root and its helpers advertise `web_fetch` in the `ask` and `bypass` modes
only when the request names an http(s) URL or a `[web_search]` backend is
configured; `web_search` is advertised only where that backend is configured.
A request that names no URL, under a configuration with no backend, reaches no
web tool. `web_fetch` is
one https GET of a `url`, answered with the final URL, the status, the server's
content type and the body as text — an HTML page converted to readable text,
anything else passed through unchanged. It is the session's own `http_fetch`
egress, not a second client: the https-only gate, the refusal of loopback,
private, link-local and ULA addresses (both written as a literal and resolved,
re-judged at every redirect hop), the wall clock and the redirect bound are the
session's, unchanged, and no credentials or cookies are sent. `max_bytes`
(4 KiB to 60 KiB, default 24 KiB) bounds the *converted text*, and a longer page
is cut head-and-tail with the elided count marked — never refused for its size.
Consent follows `shell`: `ask` puts the URL to the operator once per call,
`bypass` fetches without asking, and a headless `ask` job is refused with a
reason naming `--approval-mode bypass`. `read-only` and `never` advertise no
fetch at all, so those modes reach no host.

## Searching the web

`web_search` answers a `query` with up to `max_results` results (1 to 10,
default 5), each a title, a URL and a snippet. `allowed_domains` keeps only
results on those domains and their subdomains; `blocked_domains` drops them.
The filters are applied by Saya to the results, so the answer reports
`filtered_out` — how many the call's own filter removed — and a model that sees
two of three results is told a filter took the third.

Saya runs no search service of its own, so the tool is **off until configured**:
with no `[web_search]` table, no surface advertises it. The table names a
`provider` (`searxng` or `brave`), the `endpoint` to ask, and — for `brave`, as
a secret *reference* like every other credential here — an `api_key`. The table
is protected: a project's `.saya/config.toml` cannot configure it, retarget it,
or turn it on.

The request goes to that endpoint and nowhere else, over the same egress as
`web_fetch` — the same policy, resolve-then-deny check, wall clock and byte
bounds — with the redirect bound closed: a search that answers `302` is refused
rather than followed, because the model supplies words and never a destination.
Consent, the advertised modes and the refusals are `web_fetch`'s, worded for a
search; a configured credential reaches the wire and nothing else, and a
reference that does not resolve fails the call naming the reference, never a
value.
