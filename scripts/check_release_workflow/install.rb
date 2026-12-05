# Contract: the install scripts know every asset the release workflow publishes
# (and nothing it does not). Collects every violation before failing.
Encoding.default_external = Encoding::UTF_8
Encoding.default_internal = Encoding::UTF_8
workflow_path, root_dir = ARGV
workflow = YAML.load_file(workflow_path)
text = File.read(workflow_path)

# Matrix platform => [target triple, archive extension]. A new platform in the
# workflow fails here until the install scripts and this table learn about it.
PUBLISHED = {
  "linux-x86_64" => ["x86_64-unknown-linux-gnu", "tar.gz"],
  "linux-arm64" => ["aarch64-unknown-linux-gnu", "tar.gz"],
  "linux-musl-x86_64" => ["x86_64-unknown-linux-musl", "tar.gz"],
  "linux-musl-arm64" => ["aarch64-unknown-linux-musl", "tar.gz"],
  "macos-arm64" => ["aarch64-apple-darwin", "tar.gz"],
  "macos-x86_64" => ["x86_64-apple-darwin", "tar.gz"],
  "windows-x86_64" => ["x86_64-pc-windows-msvc", "zip"],
}.freeze

errors = []
platforms = workflow.dig("jobs", "build", "strategy", "matrix", "include").map { |e| e["platform"] }
errors << "workflow platforms #{platforms.sort} differ from install contract #{PUBLISHED.keys.sort}" unless platforms.sort == PUBLISHED.keys.sort
errors << "workflow no longer names Unix archives saya-${VERSION}-${TRIPLE}.tar.gz" unless text.include?('STAGE="saya-${VERSION}-${TRIPLE}"') && text.include?('"${STAGE}.tar.gz"')
errors << "workflow no longer names the Windows archive saya-$version-$targetTriple.zip" unless text.include?('$stage = "saya-$version-$targetTriple"') && text.include?('"$stage.zip"')
errors << "workflow no longer publishes SHA256SUMS" unless text.include?("> SHA256SUMS")

sh = File.read(File.join(root_dir, "scripts", "install.sh"))
ps = File.read(File.join(root_dir, "scripts", "install.ps1"))
PUBLISHED.each_value do |triple, ext|
  script, name = ext == "zip" ? [ps, "install.ps1"] : [sh, "install.sh"]
  errors << "#{name} does not know #{triple}" unless script.include?(triple)
  errors << "#{name} does not build the .#{ext} asset name" unless script.include?(".#{ext}")
end
known = PUBLISHED.values.map(&:first)
{ "install.sh" => sh, "install.ps1" => ps }.each do |name, script|
  errors << "#{name} does not verify SHA256SUMS" unless script.include?("SHA256SUMS")
  script.scan(/[a-z0-9_]+-(?:apple-darwin|unknown-linux-gnu|unknown-linux-musl|pc-windows-msvc)/).uniq.each do |triple|
    errors << "#{name} names unpublished target #{triple}" unless known.include?(triple)
  end
  errors << "#{name} must not use sudo" if script.lines.reject { |l| l.strip.start_with?("#") }.join.match?(/\bsudo\b/)
end
# A musl platform builds with its own target and is smoke-tested in Alpine; the
# install script must still be able to choose it (SAYA_LIBC / old glibc).
matrix = workflow.dig("jobs", "build", "strategy", "matrix", "include")
PUBLISHED.each do |platform, (triple, _)|
  next unless triple.end_with?("-musl")
  entry = matrix.find { |e| e["platform"] == platform }
  next if entry.nil?
  errors << "#{platform} must build with target #{triple}" unless entry["target"] == triple
end
errors << "package.sh cannot build a non-host target (SAYA_TARGET)" unless File.read(File.join(root_dir, "scripts", "package.sh")).include?("SAYA_TARGET")
errors << "install.sh does not honour SAYA_LIBC" unless sh.include?("SAYA_LIBC")
errors << "install.sh does not know the glibc floor (GLIBC_MIN)" unless sh.match?(/^GLIBC_MIN="\d+\.\d+"/)
errors << "workflow no longer smoke-tests the musl binary in Alpine" unless text.include?("scripts/smoke-musl-alpine.sh")
errors << "install.sh lists a Windows target; Windows installs via install.ps1" if sh.include?("windows")
unless errors.empty?
  warn errors.map { |e| "install contract: #{e}" }.join("\n")
  raise "#{errors.length} install contract violation(s)"
end
puts "install scripts cover every published release asset"
