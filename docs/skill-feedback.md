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

## Phase C: build

## Phase D: ship
