# `c3 dashboard`

A read-only page about this machine. It is served by the `c3` binary on 127.0.0.1 while the command runs.

```sh
c3 dashboard                  # prints the address: port 7833, or the next free one
c3 dashboard --open           # and open the browser
c3 dashboard --port 8000      # this port or none
c3 dashboard --once --json    # print the document the page reads, and end
c3 dashboard --add <dir>      # add a project to the list by hand
```

**What it shows**

- **Limits.** Per plan and window: how much is used, how much of the time has passed, when it resets, and what the
  pace comes to: "about 40 % will be left", "used up by Thursday", "on track". The pace is the one at the time of the
  reading. A reading older than 24 hours is marked as old and gets no forecast. A window of a few hours never speaks of
  leftovers. A plan C3 cannot read is named: `c3 budget set` records a reading by hand.
- **Models.** Per roster entry for 7 or 30 days: tokens in (without the cache) and out,
  reviews, worker tasks, failures, time, last use. `—`: the CLI reports no tokens; `≥`: some of its runs did not.
- **Runs.** What runs, what waits for a limit, and the 30 runs that finished last, over all projects.
- **Health.** Who is out, why and until when; the versions of the vendor CLIs and the last maintenance pass as C3
  recorded them.

**Where it comes from.** The files C3 writes anyway. Nothing is asked for: no vendor CLI, no quota read and no network
call is started, so a limit is as fresh as the last `c3 providers` or run left it, and "available" does not mean that the
sign-in was checked.

**Projects.** `consult`, `work` and `finish` add their repository to `<codex home>/c3/projects.json` (at most 200, the one
unused longest goes first; never sent). The repository you start the command in is shown too. Consultations are looked for
where they were started, in `.collab` and in `.c3/collab`. A folder that is gone is skipped, a repository in the temp
directory is not kept. A run that several worktrees carry counts once.

**What it cannot read** it names, and calls unknown what depends on it (a quota reading: who is out). Only regular files up to 64 MB are read. While a
slow collection runs the page keeps the last state and says since when.

**What it never shows.** Credentials or the names of their variables, endpoints, vendor messages, replies, briefs or other
file contents.

**Who can open it.** Every account of a machine reaches its loopback ports, so the printed address carries a random key
that is new with every start (`/?k=...`); without it no data is answered. The page takes it out of the address bar and
keeps it for its own tab, so a reload works; a new tab needs the printed address. With `--open` the address is an argument of the browser's command line, which other
accounts may see; without `--open` it is only printed. The page answers only requests addressed to this machine's
loopback names with its own port, only `GET`, and only `/` and `/api/state`.

**From a phone or another computer** it is reached only through a tunnel with the same port on both ends,
`ssh -L 7833:127.0.0.1:7833 <this machine>`, and then by the printed address, key included.
