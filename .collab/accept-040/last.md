# release 0.4.0 - the last lines

**Purpose:** acceptance of the answers to your last look (`.collab/accept-040/findings3.txt`, an artifact: 1 major, 7 minor). The patch
(7875e52..HEAD, about 250 lines) holds only them, and one regression of 4bef898 that the whole suite found.

- 1 (your major), 2, 4: 7d0ba1c. A recorded temporary file that exists in another temp directory keeps the record, `--cancel` exits 1 and
  names the TMPDIR to try with; the temporary files settle before the record is given up; the kept original is the file the reply came from.
- 6: 95e2296, exact paths in `--json`, the notes in a list of their own.
- 8: the CHANGELOG sentence says what the code does.
- The regression: a9c50af, `run.json` is written through the directory this process holds (`Root::of_run`), by path only when it holds none.
- 3, 5 and 7 are noted for the next version (minor).

**Decide:** is your major closed, and do these lines break an ordinary run? ACCEPT or HOLD; HOLD only for a blocker or major that a user meets
in ordinary use. Read the patch and the functions it touches, nothing else. No builds, no tests.
