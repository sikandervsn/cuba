# Launching Cuba

The hook: **a six-part robot arm built in 1.5 seconds, in a 26 MB CAD app, and an AI agent can drive every command.**
Lead with the clip, never with a feature list. Every number below is measured; don't round them up.

Assets (65 s, 60 fps, female voice-over with a comparison against Fusion, FreeCAD and SolidWorks):
`promo/cuba-square-voice.mp4` (1080×1080: LinkedIn, Instagram, Reddit) and `promo/cuba-wide-voice.mp4` (1920×1080: X, YouTube).
The script is `scripts/promo/voice.json`; each caption shows while its line is spoken. The comparison numbers and their
sources are in `scripts/promo/compare.json`: only vendor-published minimums and Cuba's own measurements, so every bar can be defended.
The README GIF is `docs/media/cuba-demo.gif` (the build, cut from the wide video).

To remake them (needs ffmpeg and Node):
1. Voice lines: Kokoro (free, local; voice `af_heart`) or ElevenLabs. Save each line of `scripts/promo/voice.json` as
   `promo/voice/<id>.raw.wav` (Kokoro) or `promo/voice/<id>.mp3` (ElevenLabs, wins over the wav), one file per `id`.
2. `node scripts/promo/voiceover.js timing` trims the lines and times the captions to them.
3. `node scripts/promo/server.js`, open `http://localhost:8140/?w=1080&h=1080&voice=1&frames=1` (and `w=1920`).
   It renders every frame (no click needed, smooth even in a hidden tab) into `promo/cuba-robot-arm-WxH-frames.mp4`.
4. `node scripts/promo/voiceover.js mix promo/cuba-robot-arm-1080x1080-frames.mp4 promo/cuba-square-voice.mp4` (same for 1920x1080).

Without `&voice=1` the recorder makes the 19 s version with generated music instead.

Site: https://cubacad.pages.dev. Repo: https://github.com/sikandervsn/cuba

Say **"free for personal and commercial use"** and **"source on GitHub"**. Never say "open source": the
licence forbids copying and modifying, and HN and Reddit will call it out. If asked, answer plainly:
"Free to use, including at work. The source is public so you can read and build it, but it isn't an open-source licence."

---

## X (one thread; post Tue–Thu, 8–10 am US Eastern; upload the wide MP4 natively)

**1/ (with the video)**
I built a parametric CAD app that's a 26 MB download.

It builds this six-part robot arm in 1.5 seconds. Real timing, not sped up.

And every click is a JSON command, so AI agents can design parts in it too.

**2/**
Why: SolidWorks is ~15 GB. Fusion needs an account and a connection.

I wanted CAD I could open in under a second, edit a part, close. Works offline, no sign-in.

**3/**
It's real parametric CAD, not a mesh toy:
sketches with constraints, extrude, revolve, sweep, loft, fillet, chamfer, shell, holes, sheet metal, assemblies, STEP/STL/3MF.
Every step stays editable in the timeline.

**4/ (with website/assets/plate.png)**
Built for AI agents from day one:
`claude mcp add cuba -- cuba mcp`
An agent sends a whole part in one call, gets volume and mass back, and renders a picture to check its own work.

**5/**
Free for personal and commercial use. Windows 10/11, no admin rights.
https://cubacad.pages.dev

What should it build next? Reply with a part and I'll post the clip.

Hashtags: none in the thread (they lower reach on X); at most `#CAD` on tweet 1.
Tags: nobody in tweet 1. Under tweet 4 you can say it works with Claude Code (`@claudeai`), which is factual; don't imply endorsement.

## LinkedIn (post the square MP4 natively; link in the first comment, not the post)

I built a parametric CAD that fits in a 26 MB download.

The video is Cuba building a six-part robot arm: 64 features, 79 commands, 1.5 seconds. That's the measured build time, played at real speed.

What makes it different:
→ Opens in under a second, works offline, no account
→ Real parametric modelling: sketches with constraints, fillets, shells, sheet metal, assemblies, STEP export
→ Every action is a command, so AI agents can design parts and engineers can keep editing every step

It's free for personal and commercial use, on Windows 10 and 11.

Mechanical engineers: what's the first part you'd try in it? I'll build the most requested one next.

#CAD #MechanicalEngineering #ProductDesign #AI #3DPrinting

**First comment:** Download and source: https://cubacad.pages.dev

## Reddit (one sub per day; read each sub's rules first; post as the maker, reply to every comment)

Upload the square MP4 as a video post where allowed, otherwise a text post with the link. No hashtags; never ask for upvotes.

**r/cad**: *I made a 26 MB parametric CAD for Windows. Here it builds a 6-part robot arm in 1.5 s. Honest feedback wanted.*
> I've been building Cuba, a small parametric CAD (sketches with constraints, extrude/revolve/sweep/loft, fillet, shell, sheet metal, assemblies, STEP/STL/3MF). It opens in under a second and works offline. The clip is the measured build time of the robot arm example, at real speed.
> What it can't do yet: drawings are basic, faces and edges don't have persistent names yet, and it's Windows only. The full list is in docs/COMPARISON.md in the repo.
> It's free for personal and commercial use: https://cubacad.pages.dev. What would stop you from using it on a real part?

**r/3Dprinting** (check the self-promotion rule): *Free 26 MB CAD that exports STL and 3MF, opens in under a second*
**r/ClaudeAI** and **r/mcp**: *I gave Claude a CAD app over MCP. It designs parts as JSON and checks its own work with a render.* Lead with the agent angle and the one-line setup.
**r/rust**: *Writing a 26 MB CAD in Rust: B-rep kernel, egui + OpenGL viewport, JSON command layer.* Talk architecture; link the repo.
**r/SideProject**: the story: why tiny CAD, what you learned, the numbers.
**r/MechanicalEngineering**: only if the rules allow tool posts; ask for feedback, don't sell.

## Hacker News (Show HN; Tue–Wed, 7–9 am US Eastern)

**Title:** `Show HN: Cuba – a 26 MB parametric CAD that AI agents can drive`
**URL:** https://cubacad.pages.dev

**First comment (post it yourself right away):**
> Hi HN, I built Cuba because opening CAD shouldn't take a minute and a login. It's a 26 MB Windows app written in Rust on the SolidCraft B-rep kernel, with an egui/OpenGL viewport.
> Every UI action is a JSON command, so the same commands run headless (`cuba run part.json`) or through an MCP server, which is how AI agents use it. The robot arm on the page is 79 commands; it builds in 1.5 s on an i7-12700H.
> Licence: free for personal and commercial use, source on GitHub. It isn't an OSI open-source licence.
> Missing today: detailed drawings, persistent face naming, macOS and Linux. I'd love feedback on the command format and on what would make it usable for your parts.

Stay in the thread for 3 hours and answer everything.

## GitHub (do once, before posting anywhere)

- **About:** "Extremely light, superfast parametric CAD for Windows. 26 MB, works offline, AI agents drive it over MCP." Website: https://cubacad.pages.dev
- **Topics:** `cad`, `parametric-cad`, `3d-modeling`, `mcp`, `mcp-server`, `ai-agents`, `rust`, `windows`, `step`, `3d-printing`
- **Social preview image** (Settings → Social preview): `website/assets/robot_arm.png`
- Put the square clip at the top of the README.
- Pin the repo on your profile; enable Discussions for feedback.

## Also worth posting on

| Where | Why |
|---|---|
| Product Hunt | One day of concentrated traffic; launch after the first wave of feedback, at 12:01 am Pacific. |
| YouTube Shorts, Instagram Reels | The square clip works as-is: "26 MB CAD builds a robot arm in 1.5 s". |
| AlternativeTo | List Cuba as an alternative to Fusion 360, FreeCAD, SolidWorks, Onshape. Search traffic for years. |
| MCP directories | The official MCP registry, mcp.so, Smithery, Glama, and the `awesome-mcp-servers` list on GitHub. |
| Dev.to, Hashnode | A build write-up ("How I made CAD fit in 26 MB") linking the site. |
| Engineering colleges, maker clubs, CAD and 3D-printing Discords | Students on low-end laptops are who this helps most. |

## Keeping it going

- **A part a week:** a short clip of a recognisable part (GoPro mount, Raspberry Pi case, drone arm) with its JSON in `studio/examples/`.
- **Answer "can it do X?" with a 15-second clip.**
- **Track:** GitHub stars, release download counts, Search Console and Bing clicks.

## Don'ts

- Don't claim it replaces SolidWorks; link the honest list in docs/COMPARISON.md.
- Don't buy followers, upvotes or stars; HN and Reddit detect and punish it.
- Don't paste the same text everywhere on the same day.
