# Read as UTF-8 whatever the caller's locale: the workflows contain em dashes,
# and a US-ASCII default makes every regex match on their text raise.
Encoding.default_external = Encoding::UTF_8
Encoding.default_internal = Encoding::UTF_8
workflow_path, manifest_path, root_dir = ARGV
workflow = YAML.load_file(workflow_path)
text = File.read(workflow_path)
checkout = "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7"
toolchain = "dtolnay/rust-toolchain@4cda84d5c5c54efe2404f9d843567869ab1699d4 # stable"
# Assert every use is pinned rather than counting uses: the guard exists to stop
# an unpinned action reaching CI, and a magic number goes stale the moment a job
# is added — which is exactly how this check came to fail.
uses_checkout = text.scan(%r{actions/checkout@\S+}).length
raise "CI has an unpinned checkout" unless uses_checkout.positive? && text.scan(checkout).length == uses_checkout
uses_toolchain = text.scan(%r{dtolnay/rust-toolchain@\S+}).length
pinned_toolchain = text.scan(%r{dtolnay/rust-toolchain@4cda84d5c5c54efe2404f9d843567869ab1699d4}).length
raise "CI has an unpinned rust-toolchain" unless uses_toolchain.positive? && pinned_toolchain == uses_toolchain
raise "CI matrix does not include Linux" unless workflow.dig("jobs", "verify", "strategy", "matrix", "os").include?("ubuntu-latest")
# The perf report script's unit tests run on a cheap Linux job, not only by hand.
perf_tests = "python3 -m unittest discover -s scripts/tests -p 'test_perf_compare_report.py'"
raise "CI does not run the perf report tests on Linux" unless workflow.fetch("jobs").values.any? { |job| job["runs-on"] == "ubuntu-latest" && job.fetch("steps", []).any? { |step| step["run"] == perf_tests } }
# macOS and Windows run lint and sharded tests. Each platform's gate keeps the
# required check name and must depend on both; the shards together must cover
# every partition, or a slice of the suite silently stops running there.
{ "macos" => ["macos-latest", 2], "windows" => ["windows-latest", 3] }.each do |key, (runner, count)|
  lint = workflow.dig("jobs", "#{key}-lint") or raise "#{runner} lint job missing"
  tests = workflow.dig("jobs", "#{key}-tests") or raise "#{runner} test shards missing"
  gate = workflow.dig("jobs", "#{key}-gate") or raise "#{runner} gate missing"
  raise "#{runner} jobs run elsewhere" unless lint["runs-on"] == runner && tests["runs-on"] == runner
  raise "#{runner} shards do not cover 1..#{count}" unless tests.dig("strategy", "matrix", "shard") == (1..count).to_a
  run = tests.fetch("steps").map { |step| step["run"] }.compact.find { |cmd| cmd.start_with?("cargo nextest run --workspace") }
  if key == "macos"
    # macOS splits by test binary: shard 1 runs the slow binaries, shard 2 is
    # exactly the complement, so every test runs once.
    slow = "binary_id(saya-cli) or binary_id(saya-cli::coding_lifecycle)"
    filters = tests.dig("strategy", "matrix", "include").to_h { |entry| [entry["shard"], entry["filter"]] }
    raise "#{runner} run does not use the shard filter" unless run&.end_with?("-E '${{ matrix.filter }}'")
    raise "#{runner} shard filters are not a complementary split" unless filters == { 1 => slow, 2 => "not (#{slow})" }
  else
    raise "#{runner} shards do not partition by #{count}" unless run&.end_with?("--partition count:${{ matrix.shard }}/#{count}")
  end
  raise "#{runner} lint is incomplete" unless (["cargo fmt --check", "cargo test --workspace --doc --locked"] - lint.fetch("steps").map { |step| step["run"] }).empty?
  raise "#{runner} gate does not keep the required check name" unless gate["name"] == runner
  raise "#{runner} gate does not need lint and shards" unless gate["needs"].sort == ["#{key}-lint", "#{key}-tests"]
  [lint, tests].each do |job|
    raise "#{runner} build jobs exceed two" unless %w[1 2].include?(job.dig("env", "CARGO_BUILD_JOBS"))
    raise "#{runner} test debug info is enabled" unless job.dig("env", "CARGO_PROFILE_TEST_DEBUG") == "0"
  end
end
resource_env = workflow.dig("jobs", "verify", "env")
raise "CI build jobs are not serialized" unless resource_env["CARGO_BUILD_JOBS"] == "1"
raise "CI test debug info is enabled" unless resource_env["CARGO_PROFILE_TEST_DEBUG"] == "0"
manifest = File.read(manifest_path)
workspace = manifest[/^\[workspace\]\n(.*?)(?=^\[|\z)/m, 1] or raise "workspace table missing"
package = manifest[/^\[workspace\.package\]\n(.*?)(?=^\[|\z)/m, 1] or raise "workspace package table missing"
raise "workspace does not use resolver 3" unless workspace.match?(/^resolver = "3"$/)
# Single-source the MSRV from the workspace manifest: clippy.toml and the CI
# MSRV job must equal it. Hardcoding the number here has already drifted once
# (1.88 -> 1.89 landed without this check noticing), so the script itself never
# names the value — it only enforces that the three declarations agree.
rust_version = package[/^rust-version = "([^"]+)"$/, 1] or raise "workspace rust-version missing"
clippy = File.read(File.join(root_dir, "clippy.toml"))
clippy_msrv = clippy[/^msrv = "([^"]+)"$/, 1] or raise "clippy.toml msrv setting missing"
raise "clippy.toml msrv #{clippy_msrv.inspect} does not match the workspace rust-version #{rust_version.inspect}" unless clippy_msrv == rust_version
member_block = workspace[/members\s*=\s*\[(.*?)\]/m, 1] or raise "workspace members missing"
members = member_block.scan(/"([^"]+)"/).flatten
raise "expected seven workspace members" unless members.length == 7
manifests = members.map { |member| File.join(root_dir, member, "Cargo.toml") }
raise "workspace member manifest missing" unless manifests.all? { |path| File.file?(path) }
package_names = manifests.map { |path| File.read(path)[/^\[package\]\n(.*?)(?=^\[|\z)/m, 1][/^name = "([^"]+)"$/, 1] }
raise "workspace package names do not match members" unless package_names.sort == %w[saya-agent saya-cli saya-config saya-connectors saya-harness saya-store saya-types]
release_version = package_names.zip(manifests).map { |_name, path| File.read(path)[/^\[package\]\n(.*?)(?=^\[|\z)/m, 1][/^version = "([^"]+)"$/, 1] }.compact.uniq
raise "workspace release versions are inconsistent" unless release_version.length == 1
manifests.each do |path|
  member_package = File.read(path)[/^\[package\]\n(.*?)(?=^\[|\z)/m, 1]
  raise "#{path} does not inherit the workspace MSRV" unless member_package&.match?(/^rust-version\.workspace = true$/)
end
publish_script = File.read(File.join(root_dir, "scripts", "publish-crates.sh"))
publish_order = publish_script[/^CRATES=\((.*?)\)$/, 1]&.split
raise "publish order does not cover every workspace crate" unless publish_order == %w[saya-types saya-config saya-store saya-agent saya-connectors saya-harness saya-cli]
msrv = workflow.dig("jobs", "msrv") or raise "MSRV job missing"
raise "MSRV job is not Ubuntu" unless msrv["runs-on"] == "ubuntu-latest"
raise "MSRV build is not serialized" unless msrv.dig("env", "CARGO_BUILD_JOBS") == "1"
raise "MSRV debug info is enabled" unless msrv.dig("env", "CARGO_PROFILE_DEV_DEBUG") == "0"
msrv_action = msrv.fetch("steps").find { |step| step["uses"]&.include?("dtolnay/rust-toolchain@") }
# The MSRV job must pin the exact toolchain release the workspace MSRV names:
# a two-component rust-version (1.89) maps to its patch-0 toolchain (1.89.0).
msrv_toolchain = rust_version.count(".") == 1 ? "#{rust_version}.0" : rust_version
raise "MSRV job toolchain #{msrv_action&.dig("with", "toolchain").inspect} does not match the workspace rust-version #{rust_version.inspect}" unless msrv_action&.dig("with", "toolchain") == msrv_toolchain
raise "MSRV action is not pinned" unless msrv_action["uses"].end_with?("4cda84d5c5c54efe2404f9d843567869ab1699d4")
commands = msrv.fetch("steps").map { |step| step["run"] }.compact
raise "MSRV workspace check missing" unless commands == ["cargo check --workspace --locked"]
puts "CI action pins, MSRV contract, and resource limits valid"
