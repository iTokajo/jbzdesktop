# Feedback on the desktopify-anything skill (first real run: jbzd.com.pl)

What in the skill was wrong, missing, unclear or slow, found while building
jbzdesktop, each with a suggested fix. Newest at the bottom of each phase.

## Phase A: research

1. **The skill assumes it is installed** (`~/.claude/skills/desktopify-anything/...`
   in step 7). It wasn't; it was read from its repo. Step 7 does say "run the
   script from wherever this file is", but the other references don't.
   *Fix:* refer to paths relative to SKILL.md everywhere (`scripts/new-project.sh`),
   and say once at the top "paths are relative to this file".

2. **The token snippet in design.md returned `null` for most selectors** on a real
   site (`header`, `article`, `[class*=card]`, `button`): jbzd uses `nav`, `.article`,
   `.article-title`, and Vue components. It also reads `color` of containers, which is
   usually `rgb(0,0,0)` inherited noise. What worked: `read_page`/`find` to get the real
   class names, then a small `pick(selector, props)` over 20–30 site-specific selectors.
   *Fix:* lead with "find the real class names first (`read_page`, `outerHTML` of one
   feed item)", and present the snippet as a helper `pick(sel, props)` plus an example
   list, not as a ready answer.

3. **Recon.md is written for JSON-first SPAs.** jbzd is server-rendered HTML with Vue
   islands: feeds are HTML, comments and search are JSON. `read_network_requests`
   only shows what the page fetched since load and filters badly; `performance
   .getEntriesByType('resource')` after scrolling the comments into view was what
   found `/comment/content/listing/<id>`. Reading the site's bundled `app.js` for
   `"/endpoint/"` strings found search, sort values and the type filter.
   *Fix:* add to recon.md: (a) "scroll lazy sections into view, then list
   `performance.getEntriesByType('resource')`", (b) "grep the site's JS bundle for
   quoted paths and `params:{…}` to find endpoints and parameter names", (c) a short
   "HTML feed" path: parse `<article>` blocks; the `scraper` crate vs. hand parsing.

4. **Replaying requests: strip-until-it-breaks gave misleading results.** The comments
   endpoint returned 404 for `per_page < 10` (a validation error shown as a bare 404
   without `X-Requested-With`) and was also flaky at the edge (same URL 404 then 200).
   I first concluded the app's User-Agent was blocked.
   *Fix:* recon.md: "change one thing at a time; copy the exact query the site sends
   (page sizes too); repeat each replay 2–3 times before concluding; send the site's
   own `X-Requested-With`/`Accept` headers".

5. **No step for the site's terms beyond "if the terms forbid…".** Finding and reading
   them took a while (jbzd's terms are a PDF; no PDF tools on the machine: `pdftotext`,
   `pypdf` and poppler were missing; a 3-line Swift PDFKit script worked).
   *Fix:* make "read the terms" an explicit recon step with what to look for
   (automated access, third-party clients, ads, protected look) and a note on reading
   PDFs on macOS (`swift` + PDFKit, or `textutil` doesn't handle PDF).

6. **Consent banner and popups** got in the way of the design capture (cookie wall,
   then a full-screen premium promo). The privacy rules say decline non-essential, which
   needed "WIĘCEJ OPCJI" → "ODRZUCENIE".
   *Fix:* one line in design.md: "dismiss the cookie banner with the most private option
   and close promos before capturing; note them as web-only chrome the app leaves out".

7. **Screenshots from the browser tool land in a session folder**, not the project.
   *Fix:* say how to get them into `docs/design/` (copy from the path the tool reports),
   and that screenshots containing the site's artwork should be git-ignored in public repos.

## Phase B: interview and proposal

8. **Name rule vs. a user-chosen name.** The skill says "never the site's trademark"
   and offers 2–3 original names. Here the user had already chosen `jbzdesktop`, a pun
   on the site's name. *Fix:* "If the user already chose a name, use it; mention the
   trademark risk once if it is close to the site's brand, then move on."

9. **Order of plan.md and the scaffold.** Step 5 writes `docs/plan.md` "in the project",
   step 7 scaffolds after approval, interview.md says "write it in the scratchpad and
   copy it in after scaffolding". The scaffold doesn't depend on any decision (only the
   name and color), so I scaffolded in the background during research.
   *Fix:* make the scaffold step A.0 or B.0 ("scaffold as soon as the name is known;
   building past the scaffold waits for approval").

10. **Showing mockups.** interview.md prefers "an inline visual or artifact", but the
    inline widget is 680 px wide and themed by the host (no dark site palettes), so it
    can't show a 1280×800 desktop mockup. The fallback ("open in the browser pane and
    screenshot") failed: the built-in browser refuses page tools on `file://` tabs.
    What worked: headless Chrome,
    `"Google Chrome" --headless=new --window-size=1320,870 --screenshot=x.png file://…/x.html`.
    *Fix:* make HTML files + headless-Chrome PNGs the default and give the command; fall
    back to a tiny `python3 -m http.server` + the browser pane when Chrome is missing.

11. **A sign-in question built on half-done recon.** I told the user "reCAPTCHA rules out
    an in-app login" because the login page loads reCAPTCHA. The user pushed back. Reading
    the JS bundle showed `POST /auth/login {login,password}` with no captcha, which was
    confirmed by a credential-free empty POST (a 422 listing only `login` and `password`).
    *Fix:* recon.md "Auth" step: find the actual login request in the JS (`/login`,
    `/auth/`, `password`), and check which fields it sends before deciding the auth
    type. A captcha script on the page doesn't mean the login call needs it.

12. **The user asked for a webview fallback for sign-in** ("micro-browser window"). The
    skill forbids webviews, but it gives no guidance for when the user asks for one.
    *Fix:* a line in recipes.md "Sign-in": if login truly needs a captcha, the options in
    order are cookie paste, a system-browser loopback flow if the site has OAuth, and only
    with the user's explicit OK a login-only OS webview (`WKWebView` via objc2) that is
    closed after taking the cookies. Say plainly that this is the one exception.

13. **The libmpv recipe has no code.** recipes.md describes the approach, but the
    working module (`mpv.rs`, ~570 lines from the video app) isn't in the skill.
    I had to find it in another project on disk.
    *Fix:* ship `template/extras/mpv.rs` (and the bundle-script lines for
    `Contents/Frameworks`) so "inline video" is a copy plus wiring.

14. **"Is there a JSON API?" deserves its own recon step.** The user was sure feed
    endpoints existed. Settling it took: the site's JS bundle, JSON `Accept` headers
    on HTML routes, the `api.` subdomain's route table (two-segment 404 messages
    reveal which prefixes exist), and public GitHub clients (`gh search repos <site>`,
    then grep their code for URLs). *Fix:* add this checklist to recon.md, including
    "search GitHub for existing clients of the site": it answered the question in minutes.

## Phase C: build

15. **The template's model doesn't fit a feed of posts.** Sections of Grid/Shelf/List
    items with one fixed image aspect per section couldn't show jbzd: every post has
    its own mix of images (each with its own aspect), videos and text blocks, plus
    coins and an action column. I replaced `model.rs`, `api.rs` and `demo.rs` and
    rewrote most of `main.rs` and `app.slint`. Reused as-is: threads, `with_app`,
    epochs, back stack, `cb!`, config, thumbs, About, window code.
    *Fix:* add a fourth layout to the template, "post feed" (variable-height rows made
    of media elements at their own aspect), since feeds of posts (Reddit, 9GAG, jbzd,
    forums) are a common kind of site. Or say plainly in step 8 that a non-grid site
    means rewriting the page model, so the estimate is right.

16. **Accessibility of new clickables.** Step 13 says the template's clickables have
    `accessible-role`. Mine didn't until verification failed: background clicks on the
    video area, the comment count and category links did nothing. *Fix:* in step 9
    or 13 add a check: every `TouchArea` needs its parent to have `accessible-role`
    and `accessible-action-default`. A grep for `TouchArea` next to `accessible-role`
    in `app.slint` would catch it before running the app.

17. **thumbs.rs crops tall images from the middle and caps downloads at 4 MiB.** Long
    memes lost their top (where the caption is), and big PNGs were cut off.
    *Fix:* top-crop when the target is taller than wide (done here), raise the cap to
    16 MiB, and document that `request(w, h)` crops, so callers pass the image's own
    aspect when they want no crop.

18. **One image callback per epoch was not enough.** The template's `request_image`
    drops results when the feed epoch changes, but a side pane (comments, avatars)
    has its own lifetime. I added a pane epoch and a UI-thread callback table so loader
    results can carry `Rc` closures. *Fix:* make `load_image(url, size, FnOnce(&App, Image))`
    the template's primitive, keyed by a caller-chosen epoch.

19. **Slint gotchas not in architecture.md:** `accessible-role: tab;` fails when the
    component has a property called `tab` (name lookup wins, error "Cannot convert int to
    AccessibleRole"). LineEdits referenced from a button handler can't be inside `if`,
    so dialogs need always-present fields with `visible`/`height: 0` (the skill mentions
    the id rule; an example of the workaround would help).

20. **Step 13's test `.app` wrapper is written by hand every time.** *Fix:* ship
    `scripts/dev-app.sh [--demo]` in the template, which writes a wrapper `.app` (test
    bundle id, shell launcher, stderr to a log) and runs `open -g` on it.

21. **What worked well:** the threading model, `with_app` + epochs, the `cb!` macro,
    infinite scroll via `content-y` (it worked first time with variable-height rows),
    the inline-titlebar code, the About dialog, `--demo`, and the Docker scripts.
    Reusing `mpv.rs` from the video app made inline video about 150 lines of wiring.

22. **Background clicks go wrong once a tall row is scrolled half out of the list.**
    Slint gives a ListView row unclipped accessibility bounds. A 1000 px video row
    scrolled up "covers" the top bar and filter chips, and every background click or
    `element_index` press there lands on that row ("Pauza", "Obrazek"). Real mouse
    clicks are fine; screen readers probably see the overlap too. Workaround for
    testing: restart the app, or test header controls before scrolling.
    *Fix:* note it in step 13. In the app, keep huge rows' accessible elements small
    (e.g. a play button rather than the whole media area), and report it to Slint.

23. **Things the review caught that the skill should check:**
    (a) I put a URL in the User-Agent "to be honest" (the skill says "honest User-Agent"),
    and it carried the user's GitHub name. The skill should say "app name and version
    only; no URLs or names".
    (b) The template's single image epoch led to cross-feed image bleed once a second
    lifetime (the pane) existed (see 18).
    (c) Infinite scroll kept every decoded image. The template's `images` cache has no bound,
    and list rows hold `Image`s forever. *Fix:* ship the "load on row init, drop far rows"
    pattern (`post_visible`) in the template, and add "scroll 20 pages, watch RSS" to step 13.
    (d) I took the site's "turn on 2FA" nag (`l_vars.tfa.prompt`) for a login 2FA step;
    reading the lazy JS chunk it loads showed what it is. Recon rule: read what a flag
    triggers before acting on its name.

25. **Navigation copied from the signed-out site goes stale after sign-in.** I hard-coded the
    Działy menu from recon (done signed out). Signed in, the site lists 6 more działy (+18) and
    more poddziały; the user noticed right after the first login.
    *Fix:* recon.md: "capture navigation both signed out and signed in (ask the user to sign
    in during recon when the site has accounts)", and architecture.md: "read menus from the
    pages the app already loads, with a built-in fallback, instead of hard-coding them".

## Phase D: ship

24. **The template's `bundle-macos.sh` doesn't bundle libmpv**, though recipes.md
    recommends it. The video app's version did, but it had two silent bugs, found here:
    (a) dylibbundler writes `LC_RPATH @loader_path/` twice and current dyld refuses the
    library ("duplicate LC_RPATH"), so (b) the app quietly loads Homebrew's libmpv
    instead. On a Mac without Homebrew it would have no video. Also, `grep -c` exits 1
    when it counts 0, which ends a `set -e` script silently.
    *Fix:* ship the bundling block from jbzdesktop's `scripts/bundle-macos.sh` (dedupe
    rpaths, set the dylib id, re-sign, `|| true` on `grep -c`). Add a check to
    packaging.md: run the bundled app and confirm with `lsof -p <pid> | grep homebrew`
    that it loads 0 Homebrew libraries.

