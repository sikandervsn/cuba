# Post drafts (not posted: for review)

All numbers are from `docs/HEAD_TO_HEAD.md` (same laptop, same parts, release builds, 9 Dec 2026).
Every draft names what SolidCraft still does better, so the comparison holds up when people check it.

---

## X / Twitter: thread

**1/**
Cuba reopens a CAD part it has built before in 0.11–0.18 s.

A plate with 400 holes takes 30 s to build in SolidCraft 0.59. Cuba builds it in 5.4 s the first time and 0.18 s every time after, with byte-identical geometry.

One 55 MB exe.

**2/**
How: Cuba remembers every finished modelling step on disk, keyed by a fingerprint of all the steps before it, along with the mesh and the volume.

Change the last step and only that step rebuilds. Changing an enclosure's vent grid took 0.76 s instead of 3.2 s.

**3/**
It also measures volume itself, straight from the exact surface maths (planes, cylinders, NURBS…), instead of a general-purpose routine:
• 400-hole plate: 0.1 s vs 3 s
• spring: 0.07 s vs 0.9 s
They agree to 15 significant digits.

**4/**
Head to head with SolidCraft 0.59 on 6 parts:
• first build: Cuba faster on 3, SolidCraft on 3 (it's still 1.6–1.9× faster on shells and sweeps)
• opened again: Cuba 2× to 166× faster on every part
• 9× smaller on disk, 4–5× less memory
• 5 of 6 volumes match to 0.001 mm³

**5/**
Edits build on a background thread, so the window never freezes. You keep turning the part while the new one is built.

Free on the Microsoft Store. Full method and every number: [link]

---

## X / Twitter: single post

Cuba reopens a part it has built before in 0.11–0.18 s. SolidCraft 0.59 rebuilds the same 400-hole plate in 30 s; Cuba builds it in 5.4 s the first time.

Same geometry to the 0.001 mm³. 55 MB vs 495 MB on disk.

Free on the Microsoft Store: [link]

---

## Reddit (r/cad, r/3Dprinting, r/rust): post

**Title:** I made a 55 MB CAD app that reopens a part it has already built in about 0.15 s. Here's a head-to-head with SolidCraft 0.59, including where it still loses

Body:

Cuba is a small parametric CAD app for Windows: sketch, extrude, fillet, shell, threads, patterns, assemblies, STEP in and out. It can also be driven from scripts and by AI agents.

I benchmarked it against SolidCraft 0.59 on six parts, on the same laptop. Both use the same modelling engine version, so the differences come from what each app does around it.

| Part | Cuba first build | Cuba opened again | SolidCraft |
|---|---|---|---|
| Plate, 400 holes | 5.4 s | 0.18 s | 30.0 s |
| Box + 6 fillets | 0.29 s | 0.11 s | 0.24 s |
| Spring | 0.36 s | 0.12 s | 0.95 s |
| Enclosure | 3.2 s | 0.11 s | 3.4 s |
| Shelled loft | 3.8 s | 0.12 s | 2.0 s |
| M10 thread | 3.1 s | 0.12 s | 1.9 s |

What makes the difference:
- **Step cache.** Every finished step is stored on disk under a fingerprint of all the steps up to it, together with the mesh and volume. Reopening a part, or editing only its last step, skips everything already built. The output is byte-identical to a fresh build; I checked 82 parts.
- **Its own exact volume.** Cuba integrates over the exact face definitions with adaptive Gauss–Kronrod rules. That is 10–30× faster than the general routine, and agrees to 1e-15.
- **Background builds.** The window never waits for the model.

Where it still loses: first builds of shells and sweeps are 1.6–1.9× slower, and SolidCraft has far more features (about 1,000 commands against Cuba's 32 feature types). The full gap list is in the write-up.

Happy to answer questions about any of it. [link to write-up] · [Store link]

---

## Hacker News: Show HN

**Title:** Show HN: Cuba – a 55 MB parametric CAD app that remembers every modelling step

Text:

Cuba is a Windows CAD app written in Rust (egui). It stores every finished modelling step on disk, keyed by a fingerprint of the history before it. Reopening a part it has built before takes 0.11–0.18 s, and editing only the last step rebuilds only that step. It also measures volumes itself, from the exact face definitions, 10–30× faster than a general mass-properties routine and agreeing to 1e-15.

Against SolidCraft 0.59 on the same engine version, the first build is faster on 3 of 6 test parts and slower on shells and sweeps. Reopening is 2–166× faster on every part. The write-up gives every number, including where Cuba loses: [link]

---

## Checklist before posting
- [ ] Replace each [link] with the real write-up and Store links.
- [ ] Re-run `tests/h2h/bench_final.sh` on the release that ships, and update the numbers if they changed.
- [ ] Never call Cuba "open source".
- [ ] Rules for each community: r/cad and r/3Dprinting limit self-promotion; read each subreddit's rules first.
