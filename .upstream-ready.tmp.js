export const meta = {
  name: 'upstream-ready',
  description: 'Review a branch exactly as upstream receives it: scripted checks, six review lenses, skeptic verify, optional fix and calibration score',
  phases: [
    { title: 'Review', detail: 'six lenses per branch on git diff merge-base..head', model: 'opus' },
    { title: 'Verify', detail: 'a skeptic per finding tries to refute it', model: 'sonnet' },
    { title: 'Fix', detail: 'mode fix: apply confirmed findings on the branch, gates, push', model: 'opus' },
    { title: 'Score', detail: 'calibration: compare with an answer key', model: 'sonnet' },
  ],
}

// args: { items: [{ key, head, base?, pr?, script?, answerKey? }], mode?: 'review' | 'fix', rounds?: number, keyFile? }
//   script: the output of upstream_ready.py for the branch; keyFile: answer key, kept out of the reviewers' reach.
//   head: the branch upstream receives (e.g. origin/up/windows); base: default upstream/master.
const LANE = args.tools || '~/code/memory/bin/openecraft'  // folder of upstream_ready.py
const MODE = args.mode || 'review'
const ROUNDS = args.rounds || 2  // calibration 2026-12-04: one round matched 12 of 15; two misses were never found

const FINDINGS = {
  type: 'object',
  properties: {
    findings: {
      type: 'array',
      items: {
        type: 'object',
        properties: {
          file: { type: 'string' }, line: { type: 'number' },
          severity: { type: 'string', enum: ['bug', 'rule', 'minor'] },
          title: { type: 'string' },
          detail: { type: 'string', description: 'what is wrong, with a concrete scenario or input and its wrong result' },
          fix: { type: 'string' },
        },
        required: ['file', 'severity', 'title', 'detail', 'fix'],
      },
    },
  },
  required: ['findings'],
}
const VERDICT = {
  type: 'object',
  properties: { real: { type: 'boolean' }, reason: { type: 'string' } },
  required: ['real', 'reason'],
}
const SCORE = {
  type: 'object',
  properties: {
    keyFindings: { type: 'array', items: { type: 'object', properties: {
      key: { type: 'string', description: 'short name of the answer-key finding' },
      matched: { type: 'boolean' }, by: { type: 'string', description: 'title of our finding that matches, or empty' },
    }, required: ['key', 'matched', 'by'] } },
    extras: { type: 'array', items: { type: 'object', properties: {
      title: { type: 'string' }, plausible: { type: 'boolean' },
    }, required: ['title', 'plausible'] } },
  },
  required: ['keyFindings', 'extras'],
}

const SETUP = (it) => `You review what the upstream maintainer of OpenECraft (nilres/OpenECraft, a Rust EPLAN-style electrical CAE editor) will receive from a pull request. Read-only: never edit files, never commit, never check out a branch in the main checkout; read code with git only.
The refs are fetched already; do not run git fetch. The change is \`git diff $(git merge-base ${it.base || 'upstream/master'} ${it.head}) ${it.head}\` (call the merge base M). Read the surrounding code at the head with \`git show ${it.head}:<path>\` and \`git grep <pattern> ${it.head}\`; a finding is often in how the change meets code it did not touch. AGENTS.md (\`git show ${it.head}:AGENTS.md\`) holds the repository rules.
Do NOT read the pull request's comments or reviews on GitHub (no gh pr view, no gh api); judge the code yourself.
Report only real problems a careful maintainer would raise, each with file:line at the head, a concrete scenario (inputs, steps, platform) and its wrong result, and the fix. No style preferences, no praise. An empty list is a valid answer.`

const LENSES = [
  ['inputs', `Lens: inputs and edge cases. Every value the change reads from a user, a file, a catalog or another program. Enumerate the classes of input each reader accepts (including the ones the standard library accepts that the author may not expect), the boundary and degenerate values, and the forms other locales and conventions use. For each class, trace what the code does and whether the result is silently wrong. Old project files whose pages or objects have id 0 or repeated ids (analysis.rs, changes.rs): typed ops that address an object by id hit the first match, and engine::diff falls back to whole-object fields; a debug_assert that guards this panics in tests but lets release builds through. Floats parsed from files ("nan", "inf" parse as f32): a NaN makes a value unequal to its own clone, so per-frame whole-value comparisons write every frame and before-checks of ops go stale. A NaN-aware comparison must reach every comparison of that value: the op's before-check (is_in) and also engine::diff's changed / changed_beside_objects, or a no-op still records a step. Names stored untrimmed by older versions while lookups trim.`],
  ['state', `Lens: state, ownership and interactions. For everything the change stores, caches, swaps, copies or keys: list each field, who owns it and when it is created, invalidated and cleared. Walk the main user scenarios step by step and check that each piece of state is read and written for the right owner at each step, that caches cannot outlive what they describe, and that the new behaviour does not silently override an existing deliberate one. After a merge of the base: nothing the base added was dropped by the resolution (new commands, entries of READ / TYPED and other tables), and counts, guard lists and doc comments still match the merged code. Coalescing or merging queued operations keeps their order with operations on a containing object. Text kept as typed in a focused field is shown only while it still describes the stored value (an undo or another pane may change it meanwhile).`],
  ['platform', `Lens: platforms and integration. How the change behaves on each target the repository builds for (Windows, macOS, Linux, the browser build) and with the operating system's own handling of input. Whether the feature reaches every member of the family it belongs to (everything the registry and the plugins offer, every kind of pane, tab or command), and whether the existing sibling code paths follow the same new rule. Behaviour the change replaces (closing a window, raising or focusing a pane, a key) keeps working, with a regression test. Editor state the change must cover: a second project open in its own window (the main project's panes must not move or change for it), and panes that are floating or hidden to an edge (they are in no dock tree, so code that falls back to the active document acts on the wrong pane).`],
  ['output', `Lens: output, files and security. Every place the change writes project or user data into another format, file, path or program: escaping and quoting, names or identifiers built from data, and whether each written record can be told apart and traced back. Check the target format's documented rules where the code claims to follow them.`],
  ['texts', `Lens: languages, documents and changelog. (1) Catalogs: crates/openecraft-i18n/src/catalog/<area>/required.tsv (English, de, fr, es) and <code>.tsv of the 16 further languages: read every new or changed text and its translations in all 20 languages for meaning and consistency with the neighbouring texts, and check what each language shows after the change. (2) Documents: the documents of crates/openecraft-site/src/docs.rs DOCUMENTS that describe the area must describe the user-visible change, and docs/de, docs/fr and docs/es must say the same as the English. (3) Changelog: a user-visible change has a fragment in changelog.d/ in the form "- **Short title:** what changed" (CHANGELOG.md itself is never edited), accurate against the final code, naming every user-visible change (also a fix that came along, e.g. a control newly enabled) and nothing that was already true before, and naming any removed parameter or other breaking change; no sentence assembled from translated fragments. (4) Doc comments that are stray or describe the wrong item. The scripted checks already found: SCRIPT_OUTPUT`],
  ['rules', `Lens: repository rules and code quality. The rules of AGENTS.md, needless repeated work, dead or duplicated code, tests that do not test what their name says, and sibling functions left inconsistent by the change (twin commands that validate the same input differently). Breaking changes to commands, tools or parameters that the PR does not state. Arrays or tables indexed by an enum that panic when a variant is added. Cloning or walking the whole project on every call or every frame. Copied bookkeeping (a second copy of a helper body or of change-set handling instead of a shared private function). Controls of one kind in one pane that take different routes (one checkbox edits a copy while its neighbour pushes a named action). A test whose checks are a subset of another test. rustfmt and doc comment wrapping.`],
]

const review = async (it, script, seen) => {
  const known = seen.length ? `\nAlready reported (do not repeat; find what they missed): ${seen.map(f => `${f.file}:${f.line || ''} ${f.title}`).join(' | ')}` : ''
  const lists = []
  for (let i = 0; i < LENSES.length; i += 2) lists.push(...await parallel(LENSES.slice(i, i + 2).map(([name, text]) => () =>
    agent(`${SETUP(it)}\n\n${text.replace('SCRIPT_OUTPUT', script || '(none)')}${known}`,
      { label: `${name}:${it.key}`, phase: 'Review', model: 'opus', schema: FINDINGS })
      .then(r => (r ? r.findings : []).map(f => ({ ...f, lens: name }))))))
  return lists.filter(Boolean).flat()
}

const verify = (it, f) => agent(`${SETUP(it)}

A reviewer claims this problem. Try hard to refute it by reading the code at ${it.head}: is the scenario reachable, is the claimed result what the code really does, is it already handled elsewhere, does the code already handle it elsewhere? Refute only on those grounds. "A design choice" or "the old code did the same" is NOT a refutation when the scenario gives a user a wrong, lost or untraceable result. Default to real=false only when the code does not support the claim.
Claim (${f.lens} lens, ${f.severity}): ${f.file}:${f.line || ''} ${f.title}
${f.detail}`, { label: `verify:${it.key}:${f.file.split('/').pop()}:${f.line || ''}`, phase: 'Verify', model: 'sonnet', schema: VERDICT })
  .then(v => ({ ...f, verdict: v }))

const sameAs = (a, b) => a.file === b.file && Math.abs((a.line || 0) - (b.line || 0)) <= 3

const run = async (it) => {
  const script = it.script || '(not run)'
  const confirmed = []
  const seen = []
  for (let round = 1; round <= ROUNDS; round++) {
    const found = []
    const all = await review(it, script, seen)
    for (const f of all) if (![...seen, ...found].some(s => sameAs(s, f))) found.push(f)
    log(`${it.key}: round ${round}, ${found.length} new findings`)
    if (!found.length) break
    seen.push(...found)
    // a problem two lenses found on their own is kept without a skeptic
    const twice = (f) => all.some(g => g !== f && g.lens !== f.lens && g.file === f.file && Math.abs((g.line || 0) - (f.line || 0)) <= 3)
    const judged = found.filter(twice).map(f => ({ ...f, verdict: { real: true, reason: 'found by two lenses' } }))
    const doubt = found.filter(f => !twice(f))
    for (let i = 0; i < doubt.length; i += 2) judged.push(...await parallel(doubt.slice(i, i + 2).map(f => () => verify(it, f))))
    const real = judged.filter(Boolean).filter(f => f.verdict.real)
    confirmed.push(...real)
    log(`${it.key}: round ${round}, ${real.length} of ${found.length} survive the skeptic`)
    if (!real.length) break
  }
  if (ROUNDS > 1 && seen.length) log(`${it.key}: stopped after ${ROUNDS} rounds at most; later rounds may find more`)
  const result = { key: it.key, head: it.head, script, confirmed, refuted: seen.length - confirmed.length }

  if (MODE === 'fix' && confirmed.length) {
    result.fix = await agent(`You fix review findings on the branch ${it.head} of OpenECraft before it goes upstream. Follow AGENTS.md. You run in your own git worktree.
Setup: git fetch -q upstream && git checkout -B fix-up/${it.key} ${it.head}
Findings (verified):
${confirmed.map(f => `- [${f.severity}] ${f.file}:${f.line || ''} ${f.title}: ${f.detail} Fix: ${f.fix}`).join('\n')}
Scripted checks:
${script}
Fix every real finding with a regression test (tests in tests.rs files); fix the scripted errors (warnings too where you can: translations of the 16 further languages). Then merge upstream/master if the branch is behind (keep upstream's work). Gates, cargo test --workspace (not nextest, nothing filtered); cargo clippy --workspace --all-targets; cargo clippy -p openecraft -p openecraft-parts-manager -p openecraft-website --target wasm32-unknown-unknown; and python -I ${LANE}/upstream_ready.py upstream/master HEAD with no errors. Commit (imperative summary, ending "Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>"), push fast-forward only: git push upstream HEAD:${it.head.replace(/^(origin|upstream)\//, '')}. Never force-push.${it.pr ? ` Do not post anything on nilres/OpenECraft#${it.pr}; list which commit fixes which of its review comments.` : ''}
Return: commits, gate results verbatim, findings fixed and skipped with reasons.`,
      { label: `fix:${it.key}`, phase: 'Fix', model: 'opus', isolation: 'worktree' })
  }

  if (it.answerKey) {
    result.score = await agent(`Score a code review against an answer key. Read the section "${it.answerKey}" of ${args.keyFile} (up to the next "## " heading): it holds the maintainer's review summary and inline findings (each "### path:line" heading is one finding; the summary may hold findings that are not tied to a line; count each distinct problem once).
Our verified findings:
${confirmed.map(f => `- ${f.file}:${f.line || ''} [${f.lens}/${f.severity}] ${f.title}: ${f.detail}`).join('\n') || '(none)'}
Our scripted checks (their errors and warnings count as ours too; mark by "script: ..." in "by"):
${script}
For every distinct problem of the key: matched=true only if one of ours names the same defect (same cause, even if worded differently). For every finding of ours that matches nothing in the key: plausible=true if it looks like a real problem the maintainer simply did not raise.`,
      { label: `score:${it.key}`, phase: 'Score', model: 'sonnet', schema: SCORE })
  }
  return result
}

const results = []
for (const it of args.items) results.push(await run(it))  // one branch at a time: few agents at once
const scored = results.filter(r => r && r.score)
if (scored.length) {
  const all = scored.flatMap(r => r.score.keyFindings)
  log(`Calibration: ${all.filter(k => k.matched).length} of ${all.length} answer-key findings matched; extras ${scored.flatMap(r => r.score.extras).length}`)
}
return results
