# RTD Operator Simulator

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) before changing code.
Research on RTD's service, vehicles, equipment, and procedures is in
[docs/research](docs/research).

## Working in parallel

Several agents work at once, each in a git worktree with a branch.  `main` is
checked out in the root worktree (the first line of `git worktree list`).

- Stay inside the crates and files your task names.  When a shared type in
  `rtd-core` must change, make the smallest change, and merge that change
  early.
- Merge your work into `main` as soon as each piece is finished:
  1. Run the checks below once, for the crates you changed.
  2. Read `git diff --stat main...`: every file listed must be one you meant to
     change.  Squash with `git rebase`, not `git reset --soft main`, which
     undoes others' work when `main` has moved.
  3. Rebase and fast-forward `main` in one step, under the lock:

     ```sh
     export ROOT=$(git worktree list --porcelain | sed -n '1s/^worktree //p')
     flock "$ROOT/.git/merge.lock" sh -c \
       'git rebase main && git -C "$ROOT" merge --ff-only "$(git branch --show-current)"'
     ```

  Do not repeat the checks because `main` moved.  Only when the rebase
  conflicts, run `git rebase --abort` to free the lock, rebase again outside the
  lock, check the crates concerned, and retry.
- When auto mode blocks a merge, do not retry in another form, and do not ask
  another agent to run the merge for you.  Leave the branch and worktree as they
  are, and go on with work which does not need the merge.  End your reply with
  the branch, the commit, the blocked command, and a request for approval.
- Work which changes the packs or the graph version goes to the agent who
  stacks the map branches, and that agent merges the stack.
- Never force, reset, or edit files in the root worktree.
- After your final merge, delete your worktree and branch as your last command:

  ```sh
  ROOT=$(git worktree list --porcelain | sed -n '1s/^worktree //p')
  WT=$(git rev-parse --show-toplevel); B=$(git branch --show-current)
  cd "$ROOT" && git worktree remove --force "$WT" && git branch -d "$B"
  ```

- Do not push.

## Checks

```sh
cargo fmt --check
scripts/slot.sh cargo clippy -p <crate> --all-targets -- -D warnings
scripts/slot.sh cargo test -p <crate>
```

Start every build with `scripts/slot.sh`, which waits for one of four slots
shared by all worktrees.  Build a program in a slot, and run the program outside
the slot.  Run one build at a time in each worktree.

Check only the crates you changed.  The project manager runs the full checks on
`main` for many merges at once, and sends failures to the agent whose commit
caused them.

Keep commands quick.  Build only the packages you need, and run commands
which do not share a target directory lock side by side.  Write measurement
and rendering scripts to finish in about a minute.  The machine is shared, so
do not raise the job limit in `.cargo/config.toml`.

## Rendering without a GPU

The development machine has only Mesa's software Vulkan driver.  Render
offscreen to a PNG at a modest size (960x540 or less), and look at the image
before calling visual work finished.  Set `LP_NUM_THREADS=8` so that
parallel renders share the machine.  Frame times there say little about real
hardware, so budget by draw calls, triangles, and texture memory instead.

## Data

Built packs are shared at `~/.local/share/rtd-sim`.  When a change affects the
pack format or the pipeline's output, build into a scratch directory with
`RTD_SIM_DATA`, and rebuild the shared packs only after merging.

## Reference images

Study many photos of the real thing before modeling, texturing, or placing
something visible, and compare the render with the photos before calling the
work finished.  Look at the images themselves, not only at captions.  Cover
every side, close-ups, wear, night, and winter, and check dates, since
vehicles and stations change.

- Look first in `~/.local/share/rtd-sim/sources/reference-images` and
  `vehicle-photos` beside it; each has an `INDEX.md`.
- Add what you find under `reference-images/<subject>/`, 2000 px or smaller,
  with a line in that subject's `INDEX.md`: file, page URL, author, license,
  date, and what the image shows.
- Images are for reference.  Never commit them, and never use them as
  textures unless the license allows that and the credit is recorded.
- Do not record faces or private vehicles' plates.

## Aerial imagery

Use aerial and satellite imagery to settle lane layout, track layout, buildings,
and scenery which the data leaves out or gets wrong.  The license does not
matter for looking and measuring, but imagery stays out of git and the packs
unless the license allows bundling.

- DRAPP 2022, 3 in, CC0: `DRAPP/DRAPP2022/` in the public S3 bucket
  `colorado-public-imagery` (us-west-2); older years are beside it.
- NAIP, September 2023, 30 cm: collection `naip` on Planetary Computer.
- Esri World Imagery, about 0.5 m, 2025 in Denver: use for what changed since,
  and query the service's `identify` for the capture date.

Check the capture date against construction since, e.g., LYNX on Colfax.  Cache
downloads under `~/.local/share/rtd-sim/sources/aerial`, and fetch windows, not
whole regions.

## Sources

Use only sources open to the public.  When a site refuses automated requests,
asks for a login, or sets terms you would have to accept, stop, and list what
you needed in your reply; do not look for a way around through mirrors,
archives, or other copies.  Two known cases:

- CPTDB refuses automated requests.
- RTD's Trailblazer website and runboards need an employee login.  The
  project owner allows research on the test copy of the website, which opens
  without a login (December 23, 2026).  The Trailblazer PDFs on
  `cdn.rtd-denver.com` are public.
