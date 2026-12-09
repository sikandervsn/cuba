# Cuba on the Microsoft Store

The Store package is an MSIX. Microsoft signs it for free, so Store installs show no "unrecognised app" or
SmartScreen warning, and Cuba updates itself through the Store. Registration is free for individuals and companies.

## 1. Developer account (you, once, about 10 minutes)
1. Go to https://storedeveloper.microsoft.com and sign in with your Microsoft account.
2. Choose **Individual** (Cuba is an independent project; Company is also free if that changes later).
3. Verify your identity with an ID and a selfie, and confirm your email.

## 2. Reserve the name (you)
Partner Center › **Apps and games** › **New product** › **MSIX or PWA app** › reserve **Cuba**.
"Cuba" was taken, so the product is **Cuba CAD** (Store ID `9PD8Q26SPX6T`, https://apps.microsoft.com/detail/9PD8Q26SPX6T).
Identity: `--name sikandervsn.CubaCAD --publisher "CN=1CF2D0A2-4670-4E07-91F6-283222233503" --publisher-name sikandervsn`.
The manifest DisplayName must match the reserved name, so it is "Cuba CAD".

Then open the app › **Product management** › **Product identity** and copy three values:
`Package/Identity/Name`, `Package/Identity/Publisher` (starts with `CN=`), `Package/Properties/PublisherDisplayName`.

## 3. Build the package (Claude, or anyone with the repo)
```powershell
cd studio; cargo build --release; cd ..
node scripts/msix.js --name "<Name>" --publisher "<CN=...>" --publisher-name "<PublisherDisplayName>"
```
Output: `dist/msix/Cuba_1.2.0.0_x64.msix`. For each update raise the version in `studio/Cargo.toml`
(the Store needs a higher number every time; the fourth number stays 0).

## 4. Submission (Partner Center › your app › Start submission)

**Pricing and availability:** Free. All markets. Visibility: public.

**Properties:** Category **Productivity**. Privacy policy URL: `https://cubacad.pages.dev/privacy` (required because the package declares runFullTrust).
Website: `https://cubacad.pages.dev`. Support contact: `https://github.com/sikandervsn/cuba/issues`.
System requirements: Minimum: 4 GB memory, graphics with OpenGL 3.3 (any integrated GPU from the last ten years). Recommended: 8 GB.

**Age ratings:** answer the IARC questionnaire: category "Productivity / utility", no violence, no user-generated
content shared with others, no purchases, no location, no personal data. Result is everyone / 3+.

**Packages:** upload `Cuba_1.2.0.0_x64.msix`. Device family: Desktop.

**Restricted capability `runFullTrust`**, justification to paste:
> Cuba is a desktop CAD application (Win32, Rust). It needs full trust to open and save design and model files
> anywhere the user chooses (.cuba, STEP, IGES, STL, 3MF), to render with OpenGL, and to provide a command-line
> alias (`cuba`) used by AI coding agents through a local MCP server. It makes no network connections.

**Store listing (English):**

Description:
> Cuba is extremely light, superfast parametric CAD for Windows. It is a 25 MB download that opens in under a second,
> works offline and needs no account.
>
> Design real parts: sketches with constraints and dimensions, extrude, revolve, sweep, loft and coil, fillets,
> chamfers, shells and holes with threads, sheet metal, assemblies with mates, and section, measure and mass
> properties. Every step lives in a parametric timeline, so you can change any number and the part rebuilds.
>
> Built for AI agents from the first line: every action is a command, so agents such as Claude can design parts
> through the built-in MCP server (`cuba mcp`), and you open the result and keep editing every step.
>
> Opens and exports STEP, IGES, STL and 3MF, including multi-part 3MF from Bambu Studio and PrusaSlicer.
> Runs on everyday laptops with integrated graphics: about 230 MB of memory with a six-part robot arm open.
>
> Free for personal and commercial use. Your designs are yours.

Short description (Store search results):
> Extremely light, superfast parametric CAD. 25 MB, opens in under a second, made for people and AI agents.

What's new in this version:
> Cuba 1.2: sketch on any plane, real modelled threads (metric, UNC, BSP, trapezoidal), tapered,
> through-all and thin extrudes, variable fillets, bosses, ribs, domes, grid and path patterns.
> Designs you opened before reopen in about a tenth of a second, and edits build in the background
> so the window never waits. Designs saved by 1.2 need 1.2 to open.

Product features (one per line):
- Parametric timeline: change any step and the part rebuilds
- Sketches with constraints and live degrees of freedom
- Extrude, revolve, sweep, loft, coil, fillet, chamfer, shell, holes with threads
- Assemblies with planar, flush and concentric mates, interference check
- STEP, IGES, STL and 3MF import and export
- Built-in MCP server so AI agents can design parts
- Opens in under a second, works offline, no account
- Section view, measure, mass properties, A4 drawings

Search terms (max 7): `CAD`, `3D modeling`, `parametric CAD`, `STEP`, `STL`, `3D printing`, `mechanical design`

Copyright: `© 2026 sikandervsn`

Screenshots (1920×1080, in this order): `dist/msix/store/screenshot-robot-arm.png`, `screenshot-f450.png`,
`screenshot-build.png`, `screenshot-compare.png`. Trailer (optional): `promo/cuba-wide-voice.mp4`.

**Submission options › Notes for certification:**
> Cuba is a desktop CAD app. To test: open it from Start, choose SKETCH › Rectangle and click twice on the grid,
> then SOLID › Extrude to make a solid; File › Export saves STEP or STL. No account or sign-in is needed, and the
> app makes no network connections. A terminal alias is included: cuba --help.

Review usually takes 1 to 3 business days. When it is live, Partner Center shows the Store link
(`https://apps.microsoft.com/detail/<Store ID>`): add it to the website's download section.
