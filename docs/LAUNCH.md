# Launching Cuba: how to make it travel

The hook is not "another CAD". It is: **"An AI agent designed a real drone frame in 3.5 seconds, in a 26 MB CAD app, and I can still edit every step."** Lead with the video, never with a feature list.

## 0. Before you post (one evening)

1. **Deploy the website**: in Vercel, *Add New → Project*, import `sikandervsn/cuba`, set **Root Directory = `website`**, no build command. Then add a custom domain if you have one (a short `.app` or `.dev` domain helps sharing).
2. **Record the hero video (30–45 s, no voice needed, captions on screen):**
   - 0–3 s: an empty Cuba window. Caption: *"I asked Claude to design a drone frame."*
   - 3–10 s: a terminal with `claude` running against `cuba mcp`, and the prompt "Design an F450 quadcopter frame: 2 plates, 4 hollow arms, 30.5 mm FC mount".
   - 10–20 s: the parts appear in Cuba. Orbit with the mouse.
   - 20–30 s: click an arm in the timeline, change the length, and watch it rebuild. Caption: *"Every step is still editable."*
   - 30–40 s: Inspect › Mass (238 g), then export STL. Caption: *"26 MB. Free. Works offline."*
   - Record with the Xbox Game Bar (Win+G) or OBS at 1080p. Export a square crop for LinkedIn and a 16:9 one for X/YouTube.
3. **Five screenshots**: the F450, the hero site section, sketch on a face, the mass properties window, the timeline with the ▲/▼ buttons.
4. **GitHub**: pin the repo, add topics (`cad`, `mcp`, `ai-agents`, `rust`, `3d-modeling`, `parametric-cad`), put the video GIF at the top of the README, and enable Discussions.

## 1. X / Twitter thread (post Tuesday–Thursday, 8–10 am US Eastern)

> 1/ I built a CAD app that's 26 MB, opens in under a second, and lets an AI agent design real parts. Here Claude designs an F450 drone frame in 3.5 seconds, and every step stays editable. 🧵 [video]
>
> 2/ Why? SolidWorks is ~15 GB, Fusion needs an account and the internet. I wanted something I could open, edit a part in, and close, and that an AI agent could drive natively.
>
> 3/ Every click in Cuba is a JSON command. That means an agent can send a whole part in one call, check the volume and mass that come back, fix the step that failed, and hand you a design you can keep editing. [screenshot: timeline]
>
> 4/ It's real parametric CAD: sketches with constraints, extrude/revolve/sweep/loft, fillets, shells, a hole wizard, sheet metal, assemblies with mates, STEP/STL/3MF.
>
> 5/ The details that make it feel like a real tool: sketch on a face, crash recovery, reorder the history, zoom to the cursor, math in every field, mass properties.
>
> 6/ Next up: **Cuba Sim**, a dedicated 3D/2D simulator. Free, Windows now. Download: [site link]. Star it if you want more: [github link]
>
> Tag @AnthropicAI and @claudeai only in the reply with the agent clip; tag people who post about MCP or AI+CAD only if the clip is genuinely relevant to them.

## 2. LinkedIn (engineers and hiring managers; post the square video natively, not as a link)

> I built a professional CAD tool that fits in a 26 MB download.
>
> Cuba is a parametric 3D CAD (sketches, constraints, fillets, assemblies, STEP export) that opens in under a second, works offline and needs no account.
>
> The part I'm most excited about: it's built for AI agents. Every action is a command, so an agent like Claude can design a part (this F450 drone frame took 3.5 seconds) and an engineer can open it and keep editing every step.
>
> It has the everyday details engineers expect: sketch on a face, crash recovery, reorder the feature history, mass properties with centre of mass.
>
> Next: Cuba Sim, a dedicated simulation tool for 3D and 2D physics.
>
> Free for personal and commercial use. Link in the first comment. Feedback from mechanical engineers is very welcome: what would make you try it on a real part?
>
> #CAD #MechanicalEngineering #AI #OpenSource #3DPrinting

Put the link in the **first comment**, not the post (LinkedIn shows posts with links to fewer people).

## 3. Hacker News (Show HN; Tuesday–Wednesday, 7–9 am US Eastern)

**Title:** `Show HN: Cuba – a 26 MB parametric CAD that AI agents can drive (Rust)`

**First comment (post it yourself straight away):** what it is, why you built it, how it works (Rust, the SolidCraft B-rep kernel, egui + OpenGL, MCP server, JSON commands, batch mode), what's honestly missing (see docs/COMPARISON.md), and what you want feedback on. Stay in the thread for the first 3 hours and answer everything.

## 4. Reddit (follow each sub's self-promotion rules; post as a maker sharing work, not an ad)

| Subreddit | Angle |
|---|---|
| r/cad, r/MechanicalEngineering | "I built a lightweight parametric CAD; here's the honest list of what it can't do yet" |
| r/3Dprinting, r/functionalprint | "Opens Bambu/Prusa 3MF and STL; design and export a print in a 26 MB app" |
| r/rust | the architecture: kernel, batch booleans, GPU viewport in egui |
| r/ClaudeAI, r/LocalLLaMA, r/mcp | the agent demo and `claude mcp add cuba -- cuba mcp` |
| r/Multicopter, r/fpv | the F450 frame JSON, free to remix |

## 5. Product Hunt (once you have ~20 GitHub stars and the video)

Tagline: **"Professional CAD in 26 MB, built for AI agents."** Gallery: video first, then the 5 screenshots. Launch at 12:01 am Pacific, and tell your network the evening before.

## 6. What keeps it growing after day 1

- **A part a week**: post a short clip of an agent designing something people recognise (a GoPro mount, a Raspberry Pi case, a drone arm) with the JSON in the repo's `examples/`.
- **"Can it do X?" replies**: when someone asks, record the answer as a 15 s clip.
- **Cuba Sim teasers**: a stress colour map on a drone arm, then a waitlist (GitHub "Watch → Releases" until the site has a form).
- **Collaborate with the MCP ecosystem**: get listed in MCP server directories, and send the agent guide (`/llms.txt`) to people building AI-CAD.
- **Numbers to track**: GitHub stars, release downloads (the GitHub API shows a download count per asset) and site visits (Vercel Analytics, one click to enable).

## What not to do

- Don't claim it replaces SolidWorks. Say it's the fastest way to open, edit and generate parts, and link the honest roadmap in docs/COMPARISON.md. Engineers trust that more.
- Don't buy followers or upvotes; HN and Reddit punish it.
- Don't post the same text everywhere on the same day; adapt the angle per channel.
