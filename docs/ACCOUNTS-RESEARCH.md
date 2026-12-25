# Accounts research (December 2026)

Written before the code. What Hex does today is in [ARCHITECTURE.md](ARCHITECTURE.md) and [privacy.md](privacy.md).

Scope: how open-source launchers sign in and list owned games today, for the "Аккаунты" feature of Hex Launcher.
Method: read current sources (GitHub raw, 2026-12-12) of Playnite library plugins (JosefNemec/PlayniteExtensions, Jeshibu/PlayniteExtensions), Heroic, heroic-gogdl, Legendary, FriendsOfGalaxy Ubisoft plugin; HTTP-status probes with curl (no sign-in, no cookies); the login page of EA opened once in the built-in browser pane (clean profile), nothing typed.

Legend: VERIFIED = seen in current source or probed today. UNVERIFIED = from memory/inference, must be tested with a real account by the user before shipping.

## 0. Summary and recommendation

| Store | Method | Reliability | Ship as |
|---|---|---|---|
| Steam | store.steampowered.com login in own WebView, then owned apps via cookies/page token | high | normal |
| Epic | epicgames.com/id/login -> authorization code -> Legendary/Heroic public client token | high (stable for years) | normal |
| GOG | auth.gog.com Galaxy public client, code -> token, galaxy-library | high | normal |
| EA | signin.ea.com session + drop-api Bearer + juno GraphQL persisted query | low: broke 3 times in 2026 (Mar, Apr, Jun fixes; Dec 11 issue 114 open) | "бета", clear failure message |
| Ubisoft | no maintained open-source online path | none | not offered (card: открыть лаунчер, видны когда установлены) |
| Riot, Battle.net | no public library API | n/a | open launcher / download only |

Common design for all: one WebView window per store with `data_directory = <data>\webview\accounts\<store>`, host line shown from the real current URL, navigation intercepted in Rust (`on_navigation`) for code capture where the flow redirects, cookies read in Rust (`cookies_for_url`) where it does not. Rust makes the API calls (reqwest), sends the token only to that store's hosts.

## 1. Steam

Source: PlayniteExtensions/source/Libraries/SteamLibrary/Services/SteamStoreService.cs, PlayerService.cs, ClientCommService.cs, SteamServiceAggregator.cs (VERIFIED, current master).

* Login page: `https://store.steampowered.com/login/` (200 today). Playnite opens `https://store.steampowered.com/explore/` which 302s to `https://store.steampowered.com/login/?redir=explore%2F&redir_ssl=1` when not signed in (VERIFIED). Use the `/login/` URL, 2FA (Steam Guard mobile) works because it is the real page.
* Login done detection (Playnite): after each page load, read the page; if URL contains `/login` -> not yet; otherwise parse element `#application_config`, attributes `data-userinfo` (JSON: `logged_in`, `steamid`) and `data-store_user_config` (JSON: `webapi_token`). If `logged_in` and token present -> success, close window. In Hex without a JS return channel: poll `cookies_for_url("https://store.steampowered.com")` until cookie `steamLoginSecure` exists (value `<steamid64>%7C%7C<JWT>`; the JWT is the web access token) (cookie name/format UNVERIFIED here, widely used), and/or add an `initialization_script` + remote capability for `store.steampowered.com` that invokes a Hex command with `{steamid, webapi_token}` from `#application_config` (UNVERIFIED, needs capability test).
* Owned games, preferred (Playnite order in aggregator): `GET https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?format=json&access_token=<webapi_token>&steamid=<id>&include_appinfo=true&include_played_free_games=true&include_free_sub=false&language=<lang>` -> `response.games[]` with `appid, name, playtime_forever, img_icon_url`. Gives names and playtime in one call. Playnite retries up to 5 times on HTTP 429 with 5 s pause ("Steam Web API likes to return 429 even if you don't make a request in several hours").
* Fallback 1 (Playnite): `GET https://api.steampowered.com/IClientCommService/GetClientAppList/v1/` with `access_token`.
* Fallback 2 (what the task asked for): `GET https://store.steampowered.com/dynamicstore/userdata/` with the session cookies -> JSON with `rgOwnedApps` (appids only), `rgOwnedPackages`, `rgWishlist`... Probed unauthenticated: 200 with empty `rgOwnedApps` (VERIFIED), so empty list = not signed in, not an error. Names must then come from the existing Steam art/name pipeline (or `https://store.steampowered.com/api/appdetails?appids=<id>&l=<lang>`, rate limited ~200 requests / 5 min, UNVERIFIED).
* Token lifetime: the page `webapi_token` is a short-lived JWT (about a day; UNVERIFIED). No refresh endpoint is used by Playnite: it re-reads a token from an offscreen WebView in the same profile (`GET /explore/`). Hex equivalent: keep the WebView2 profile folder, on refresh open a hidden window of that profile at `https://store.steampowered.com/` and re-read cookies/config. If it lands on `/login` -> "нужно войти снова". Therefore for Steam the stored "token" is only a cache; the real credential is the WebView profile (sign-out must delete that folder: matches the spec).
* `/login/` and the API host answer: `api.steampowered.com/IPlayerService/GetOwnedGames/v1/` -> 401 without token (VERIFIED, expected).
* Local account without sign-in: Steam client file `<SteamPath>\config\loginusers.vdf`, entries by SteamID64 with `AccountName`, `PersonaName`, `MostRecent` (UNVERIFIED in this run; format well known). Show `PersonaName` of `MostRecent "1"` as "в клиенте Steam: <name>". Read-only, no tokens in that file are to be touched.
* Install URI: `steam://install/<appid>`.
* Download page: `https://store.steampowered.com/about` (200).
* Reliability: high. Risk: Valve changes `application_config` layout (Playnite already moved from cookies to this).

## 2. Epic Games

Sources: Playnite EpicLibrary/Services/EpicAccountClient.cs, Legendary `legendary/api/egs.py` and `core.py`, Heroic `src/backend/constants/urls.ts`, `frontend/screens/WebView/index.tsx`, `storeManagers/legendary/user.ts` (VERIFIED).

* Public launcher client (same in Playnite and Legendary): client id `34a02cf8f4414e29b15921876da36f9a`, client secret `daafbccc737745039dffe53d94fc76cf` (Legendary `_pw_basic`). Basic auth = base64(`id:secret`). These are Epic Games Launcher's own public credentials, not Hex's.
* Login page: `https://www.epicgames.com/id/login?responseType=code` (Playnite and Heroic). Probed with curl: 403 (Cloudflare bot challenge for non-browsers; expected, WebView passes; UNVERIFIED in WebView). Alternative that Legendary documents: `https://legendary.gl/epiclogin` -> 302 to `https://www.epicgames.com/id/login?redirectUrl=https%3A//www.epicgames.com/id/api/redirect%3FclientId%3D34a02cf8f4414e29b15921876da36f9a%26responseType%3Dcode` (VERIFIED, 302 today).
* Code capture: after login Epic shows `https://www.epicgames.com/id/api/redirect?clientId=34a02cf8f4414e29b15921876da36f9a&responseType=code`, JSON `{"redirectUrl":"https://localhost/launcher/authorized","authorizationCode":"<code>",...}` (unauthenticated probe returned this shape with `authorizationCode:null`, VERIFIED, 200). Playnite captures it by watching for navigation to `localhost/launcher/authorized?code=([a-zA-Z0-9]+)`; Heroic/Legendary users paste `authorizationCode`. For Hex: `on_navigation` matching `https://localhost/launcher/authorized?code=...` (cancel the navigation); fallback: read page JSON (needs return channel, see Steam). Never log the code.
* Token exchange: `POST https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/token` (405 on GET, endpoint alive, VERIFIED), headers `Authorization: basic <b64>`, `Content-Type: application/x-www-form-urlencoded`, body `grant_type=authorization_code&code=<code>&token_type=eg1`. Response: `access_token, refresh_token, expires_in/expires_at, refresh_expires_at, account_id, displayName`.
* Refresh: same URL, `grant_type=refresh_token&refresh_token=<rt>&token_type=eg1`. Legendary reuses the session when more than 600 s remain, else refreshes; `InvalidCredentialsError` -> clear and require login. Lifetimes from memory: access about 8 h, refresh about 28 days, rolled on every use (UNVERIFIED). Hex: refresh on app start and before sync; if refresh fails with invalid_grant -> "нужно войти снова".
* Owned games: `GET https://library-service.live.use1a.on.epicgames.com/library/api/public/items?includeMetadata=true&platform=Windows` with `Authorization: bearer <access_token>`, paginated: append `&cursor=<nextCursor>` while `responseMetadata.nextCursor` exists (Playnite). 401 without token (VERIFIED). Items carry `appName, namespace, catalogItemId, sandboxType, recordType`. Playnite resolves names: `GET https://catalog-public-service-prod06.ol.epicgames.com/catalog/api/shared/namespace/<namespace>/bulk/items?id=<catalogItemId>&country=US&locale=en-US&includeMainGameDetails=true` (401 without token, VERIFIED), cached locally. Skip non-game records (Playnite filters by `sandboxType`/ main game; DLC and engine assets show up in the library; details UNVERIFIED, test with real library).
* Hosts: Playnite reads them from the installed launcher's portal config and falls back to the three hosts above; hardcode these three.
* Install URI: `com.epicgames.launcher://apps/<appName>?action=install` (Playnite uses `...apps/<appName>?action=launch&silent=true` for launch; the `install` action is UNVERIFIED). EA-published games in the Epic library should be skipped or marked (Playnite wiki: they need the EA app).
* Recent breakage: Heroic issue 6212 "Epic logins result in error 503" (2026-12-03, closed) and long-standing issues 4099/5959 about 503 at login (server side, not API change). Legendary repo moved to `legendary-gl/legendary`, last push 2026-11-04. No client id change seen.
* Download page: `https://store.epicgames.com/download` answers 403 to curl (Cloudflare), fine in a browser.
* Reliability: high.

## 3. GOG

Sources: heroic-gogdl `gogdl/auth.py`, Heroic `WebView/index.tsx`, `storeManagers/gog/library.ts`, `user.ts`; Playnite GogLibrary/Services/GogAccountClient.cs (VERIFIED).

* Public Galaxy client: `client_id=46899977096215655`, `client_secret=9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9`, redirect URI `https://embed.gog.com/on_login_success?origin=client`.
* Login URL (Heroic): `https://auth.gog.com/auth?client_id=46899977096215655&redirect_uri=https%3A%2F%2Fembed.gog.com%2Fon_login_success%3Forigin%3Dclient&response_type=code&layout=galaxy`. Probed: 302 to `https://login.gog.com/auth?client_id=...&layout=galaxy&redirect_uri=...&response_type=code` (VERIFIED, alive; the host line will show `login.gog.com`).
* Code capture: Heroic matches navigation to `https://embed.gog.com/on_login_success?` and reads `code` from the query. Probe of that URL without code: 500 (irrelevant, Hex cancels the navigation in `on_navigation`).
* Token exchange: `https://auth.gog.com/token` with `client_id, client_secret, grant_type=authorization_code, code, redirect_uri=https://embed.gog.com/on_login_success?origin=client` (gogdl sends these as query parameters of a GET; probe without params: 400, alive, VERIFIED). Response: `access_token, refresh_token, expires_in (3600), user_id, session_id`.
* Refresh: same endpoint, `grant_type=refresh_token&refresh_token=<rt>` + client id/secret; response carries a new refresh token that must replace the old one. Hex: refresh when `expires_in` is near or on 401.
* Owned games, primary (Heroic): `GET https://galaxy-library.gog.com/users/<user_id>/releases` with `Authorization: Bearer <access_token>`, loop with `page_token` from `next_page_token`; keep entries with `platform_id == "gog"` (`external_id` = product id). 401 without token (VERIFIED). Note the Heroic bug: an empty later page discards earlier pages; Hex must accumulate.
* Owned games, alternative asked in the task: `GET https://embed.gog.com/user/data/games` -> `{"owned":[<ids>]}`. Without auth it 302s to `##openlogin` (VERIFIED); whether it accepts the Bearer token is UNVERIFIED (Galaxy plugins use it with the token). Use galaxy-library first, this as fallback.
* Names/art: `GET https://api.gog.com/products/<id>?locale=<lang>` (200 without auth, VERIFIED; Heroic adds Bearer optionally). Playnite instead uses the web session: `https://menu.gog.com/v1/account/basic` (200, `isLoggedIn`, `username`) and `https://www.gog.com/u/<username>/games/stats?sort=recent_playtime&order=desc&page=<n>`, legacy `https://www.gog.com/account/getFilteredProducts?hiddenFlag=0&mediaType=1&page=<n>&sortBy=title`: not needed.
* Account name: `GET https://users.gog.com/users/<user_id>` with Bearer (Heroic) -> `username`.
* Install: `GalaxyClient.exe /gameId=<id> /command=installGame` on Windows (the call of Playnite's GOG plugin; not documented by GOG, UNVERIFIED here), the game's page `goggalaxy://openGameView/<id>` on macOS (UNVERIFIED here).
* Rate limits: none documented; sync once per start/manual.
* Download page: `https://www.gog.com/galaxy` (200).
* Reliability: high; gogdl pushed 2026-12-10, only download-side issues open (login loop on IPv6 timeouts, closed).

## 4. EA

Source: Jeshibu/PlayniteExtensions `source/EaLibrary/Services/EaWebsite.cs` (main, last commit touching EaLibrary 2026-11-18, "EA 3.2.3: fixed broken authentication"; earlier "3.2.2 fixed game import" 2026-04-15, "3.2.1 fixed broken game import" 2026-03-05) (VERIFIED). Issue 114 (opened 2026-12-11, open, backlog): login shows 404, second user confirms, no fix.

* What the plugin does: opens `https://www.ea.com/login` in a WebView, deleting cookies matching `.*\.ea\.com`; success = current URL equals `https://www.ea.com/`. Then it loads `https://www.ea.com/sales/deals` offscreen and sniffs the `Authorization: Bearer <token>` header of any request to `https://drop-api.ea.com/` (no OAuth client of its own). Owned games: `GET https://service-aggregation-layer.juno.ea.com/graphql?operationName=getPreloadedOwnedGames&variables=<json>&extensions={"persistedQuery":{"version":1,"sha256Hash":"779f1cd1355699752e20c0b3877847f4e3010ef5de131c248e98f8eff84f0718"}}` with Bearer; variables: `isMac=false, addFieldsToPreloadGames=true, locale=en, limit=500, next=<offset>, type=[DIGITAL_FULL_GAME,PACKAGED_FULL_GAME], entitlementEnabled=true, storefronts=[EA,STEAM,EPIC], ownershipMethods=[...], platforms=[PC]`; paginate by `data.me.ownedGameProducts.next`. Playtime: persisted query `GetGamePlayTimes` hash `3f09b35e06b75c74d8ec3e520a598ebb5e2992b1e1268b6dd3b8ed99b9fafb29`. Names: POST same endpoint, query `getLegacyCatalogDefs` with `offerIds`.
* Today's probes: `https://www.ea.com/login` is a real 404 (page title "404 - Official EA Site" in the browser pane; curl gets a connection reset; `https://www.ea.com/en/login` 307s to `/login`). `https://www.ea.com/`, `/sales/deals`, `/ea-app` 200. `https://drop-api.ea.com/` 301 -> `/api`. `https://service-aggregation-layer.juno.ea.com/graphql` 400 without params (alive).
* Working login page found: `https://myaccount.ea.com/` (301 -> `/cp-ui/aboutme/index?gameId=ebisu` -> 302 `/am/ui/account-information`) which, signed out, lands in the browser on `https://signin.ea.com/p/juno/login?execution=<id>&initref=https://accounts.ea.com:443/connect/auth?response_type=code&redirect_uri=https://myaccount.ea.com/am/callback/authorization&code_challenge_method=S256&state=...&prompt=login&client_id=AM_SERVER_WEB_APP&code_verifier=...` (VERIFIED: page title "ВОЙТИ", no credentials typed). That is EA's own account OAuth (client `AM_SERVER_WEB_APP`, PKCE) and returns to myaccount.ea.com after sign-in. `https://signin.ea.com/p/juno/login` alone also 302s to a login execution (VERIFIED).
* Open question (not resolved, needs a real sign-in by the user): which first-party page issues the `drop-api.ea.com` Bearer after a `myaccount.ea.com` session. The EA app / ea.com games pages (`https://www.ea.com/games/library`, 200) are the likely place; the token is obtained by observing request headers, which Tauri/WebView2 does not expose directly. Options: (a) WebView2 `WebResourceRequested` via the `webview2-com` crate on `ICoreWebView2` (Tauri `with_webview` gives access; UNVERIFIED, doable on Windows), (b) `initialization_script` that wraps `fetch`/`XMLHttpRequest` on pages of `www.ea.com` and reports the Authorization header of `drop-api.ea.com` calls to Rust (needs remote-URL capability; UNVERIFIED), (c) the EA account OAuth: `accounts.ea.com/connect/auth` with the client the EA app uses (`juno_pc_client`, redirect `qrc:///html/login_successful.html`; `accounts.ea.com/connect/auth` answers 400 without params; the client id is public in launcher traffic but NOT confirmed in any source read today, UNVERIFIED, do not rely on it).
* Reliability: low. Session is short-lived (plugin issue text: users must re-authenticate often), GraphQL persisted-query hashes are tied to ea.com's frontend build and change (3 breakages in 2026), and the login URL moved. 
* Recommendation: ship as "бета". Implementation order: sign-in at `https://myaccount.ea.com/` (host line `signin.ea.com`), then load `https://www.ea.com/sales/deals` hidden in the same profile and sniff the drop-api Bearer by (a) or (b); call the persisted query; on any HTTP 4xx/400 `PersistedQueryNotFound` or empty token show "EA изменил сайт, список купленных игр недоступен (бета)", keep local games working. Keep the hash and variables in one constants block so a hotfix is a one-line change. Install: open the EA app (no stable install URI confirmed; use "open launcher" `origin2://` / EA app exe from the existing adapter).
* Download page: `https://www.ea.com/ea-app` (200).

## 5. Ubisoft

Sources: FriendsOfGalaxy/galaxy-integration-uplay (`src/backend.py`, `consts.py`, last push 2023-10-09, effectively unmaintained), PlayniteExtensions UplayLibrary (local only: reads the installed launcher cache, no online login; VERIFIED).

* Old web flow: login `https://connect.ubisoft.com/login?appId=b8fde481-327d-4031-85ce-7c10a202a700&genomeId=<id>&lang=en-US&nextUrl=https://connect.ubisoft.com/ready`; the plugin extracts `ticket`, `rememberMeTicket`, `sessionId`, `userId` from the page's local storage, then `POST https://public-ubiservices.ubi.com/v3/profiles/sessions` (headers `Ubi-AppId`, `Authorization: Ubi_v1 t=<ticket>` or `rm_v1 t=<rememberMeTicket>`) and `POST https://public-ubiservices.ubi.com/v1/profiles/me/uplay/graphql` for owned games.
* Today: the login page `connect.ubisoft.com/login?appId=...` still answers 200, but `https://connect.ubisoft.com/ready` is 404, `.../v3/profiles/sessions` 400 and `.../uplay/graphql` 403 without credentials (alive but the exact current contract is unknown). `account.ubisoft.com` 307 -> `https://www.ubisoft.com/account/`. Also `ubisoftconnect.com` 301 -> `redirection.ubisoft.com`, Ubisoft Connect page `https://www.ubisoft.com/en-us/ubisoft-connect` 200.
* No maintained open-source project does this in 2026, requires reading tickets out of storage of Ubisoft's page, so it cannot be tested without a real sign-in and may violate expectations. Recommendation: NOT offered. Card: "игры видны, когда установлены" + "Открыть лаунчер" / "Скачать" (`https://www.ubisoft.com/en-us/ubisoft-connect`, 200).

## 6. Riot, Battle.net

No public library API (Playnite has no online library for Riot; Battle.net plugin is local). Cards: "игры видны, когда установлены", "Открыть лаунчер", "Скачать" -> `https://download.battle.net` (307 -> `/en-us/`), `https://playvalorant.com` (307 -> `/ru-ru/`) or `https://www.riotgames.com` (302 -> `/en`). All VERIFIED answering.

## 7. Implementation notes for Tauri 2 (UNVERIFIED, must be prototyped)

* Separate profile: `WebviewWindowBuilder::data_directory(<data>\webview\accounts\<store>)` (WebView2 user data folder). Sign-out: close window, delete token, remove folder (retry, WebView2 may hold locks briefly).
* Host line/lock: take the host from `WebviewWindow::url()` after each `on_navigation`, show only if scheme is https; refuse navigation outside an allow-list per store (steampowered.com, steamcommunity.com, epicgames.com, gog.com, ea.com, ubisoft.com ...).
* Code capture without JS bridge: `on_navigation` (Epic `localhost/launcher/authorized?code=`, GOG `embed.gog.com/on_login_success?...code=`), returns false to cancel and closes the window. Steam: poll `cookies_for_url`.
* Tokens: DPAPI CurrentUser (`CryptProtectData`) into `<data>\accounts.dat`; Steam/EA may store only metadata (name, count, last sync), since their credential is the profile.
* Rate/safety: sync at most once per launch plus manual refresh; backoff on 429 (Steam up to 5 retries, 5 s).

## 8. What was not verified

* No real sign-in was made by me (by rule). So: Epic redirect shape after real login, Epic `sandboxType` filtering, GOG `user_id`/`embed.gog.com/user/data/games` with Bearer, Steam `steamLoginSecure`/`application_config` today, EA token capture, all install URIs are unproven in this environment.
* Token lifetimes are from memory.
* Epic and Steam download pages and Epic login page were only probed with curl (Cloudflare 403 for Epic).

## 9. Friends (Steam, Epic, EA, Xbox, GOG) - for the friends panel

Goal: one merged list of who is online and what they play, from the sign-ins the user already made. No chat in Hex ("Написать" is a deep link that opens the platform's own client). No Web API key, no scraping of public profiles as the main path (private profiles must work). Code: `hex-accounts/src/friends.rs`, `xbox.rs`; state and schedule: `hex-app/src/friends.rs`.
Nothing here was run against a real account (rule: nobody signs in during development); every answer shape below is the one the parsers expect and the fixtures are hand-written.

| Platform | Source | Status shipped |
|---|---|---|
| Steam | (without a sign-in: the same two calls with the user's optional Web API key `key=`, public friend lists only) `api.steampowered.com/ISteamUser/GetFriendList/v1/?access_token=<JWT from steamLoginSecure>&steamid=<me>&relationship=friend`, then `ISteamUser/GetPlayerSummaries/v2/?access_token=..&steamids=<up to 100>` (personastate, gameid, gameextrainfo, avatarfull) | shipped; local fallback `userdata/<id32>/config/localconfig.vdf` -> `friends` (names, avatar hash, no status) |
| Epic | `friends-public-service-prod.ol.epicgames.com/friends/api/v1/<accountId>/summary` + `account-public-service-prod03.../account/api/public/account?accountId=..` (names, 100 per call), with the launcher token Hex already holds | shipped as a list WITHOUT status: Epic presence is XMPP (`xmpp-service-prod.ol.epicgames.com`), there is no REST endpoint for "online / playing"; the panel says so ("статус недоступен") instead of guessing |
| Xbox / Microsoft | optional separate sign-in, see below; `peoplehub.xboxlive.com/users/me/people/social/decoration/detail,presenceDetail` | shipped, off until the user signs in; response shape UNVERIFIED |
| EA | beta: the same juno gateway and Bearer token the owned-games call uses, a GraphQL `me { friends { items { player presence } } }` read; no friends endpoint is documented, so the shape is UNVERIFIED and the parser is tolerant | shipped as beta, fails quietly (no line on screen, the last list stays). Real EA friends may need another protocol; then the platform simply shows nothing |
| GOG | the Galaxy friends API needs the Galaxy client's own token scopes, not the public library token Hex uses | not shipped |

### Xbox sign-in (friends only)
* Same public-client idea as Epic: the user signs in on `login.live.com` in a separate window (`xbox-signin`, own WebView2 profile `<data>\webview\friends-xbox`, removed on sign-out). Authorize URL: `login.live.com/oauth20_authorize.srf?client_id=00000000402b5328&response_type=code&redirect_uri=https://login.live.com/oauth20_desktop.srf&scope=service::user.auth.xboxlive.com::MBI_SSL&state=<nonce>`. `00000000402b5328` is Microsoft's public client id that open-source launchers use; it is not a Hex secret. Microsoft can change or restrict it; then the sign-in fails with a plain message and Xbox stays off.
* Navigation gate (`xbox::nav_decide`): only https pages of Microsoft / Xbox suffixes load; the redirect to `oauth20_desktop.srf` is cancelled and its `code` is kept only when `state` equals this window's nonce; everything else is blocked; pop-ups are refused.
* Chain: code -> `login.live.com/oauth20_token.srf` (access + refresh token) -> `user.auth.xboxlive.com/user/authenticate` (RpsTicket `d=<access>`, relying party `http://auth.xboxlive.com`) -> `xsts.auth.xboxlive.com/xsts/authorize` (relying party `http://xboxlive.com`) -> `Authorization: XBL3.0 x=<uhs>;<xsts>` on peoplehub (`x-xbl-contract-version: 5`). The XSTS token (about 16 h) is cached in memory only; the Microsoft refresh token lives in `accounts.dat` (DPAPI) under the key `xbox`. XSTS error 2148916233 (no Xbox profile) and the child-account codes get their own plain lines.
* Hosts are an exact list (`xbox::API_HOSTS`, `UreqHttp::for_hosts`): login.live.com, user.auth.xboxlive.com, xsts.auth.xboxlive.com, peoplehub.xboxlive.com. Avatars come from `images-eds-ssl.xboxlive.com` only (one extra `img-src` host in the CSP).
* Presence: `presenceState` Online/Offline; the game is the `presenceDetails` entry with `IsGame` (primary first), its `PresenceText` is used as the title. UNVERIFIED: if a real answer names the title elsewhere, change `parse_people` only.
* Deep links ("Профиль" / "Написать"): Steam `steam://url/SteamIDPage/<id>` and `steam://friends/message/<id>`; Xbox profile `https://www.xbox.com/play/user/<gamertag>`; Epic profile `https://www.epicgames.com/id/<name>`. Epic and Xbox have no chat link we can rely on, so the item is hidden for them. Links are built in Rust from the cached friend, never from a string the page sends.

## 10. Play time the stores report

Read 2026-12-23 in the sources named. No request was made with an account; all fixtures are hand-written, so every answer shape is UNVERIFIED against a real one.

* **Epic**: `GET https://library-service.live.use1a.on.epicgames.com/library/api/public/playtime/account/<accountId>/all` with the launcher token -> `[{ accountId, artifactId, totalTime }]`. `artifactId` = app name, seconds. JosefNemec/PlayniteExtensions `EpicAccountClient.cs`, `EpicLibrary.cs`; the same in Heroic `legendary/playtime.ts` (divides by 60 for minutes).
* **GOG, account**: `GET https://gameplay.gog.com/games/<id>/users/<userId>/sessions` with the Galaxy token -> `{ time_sum }`, minutes. Heroic `gog/games.ts` (`getGOGPlaytime`). One game per request. Playnite's `gog.com/u/<name>/games/stats` needs the web session: not used.
* **GOG, local**: `galaxy-2.0.db`, `GameTimes(releaseKey, minutesInGame)`, `LastPlayedDates(gameReleaseKey, lastPlayedDate)`. AB1908/GOG-Galaxy-Export-Script `galaxy_library_export.py`; GOG forum. Galaxy was not on the development PC.
* **EA**: persisted query `GetGamePlayTimes` on the juno gateway, variables `{ gameSlugs: [slug] }` -> `data.me.recentGames.items[] { gameSlug, lastSessionEndDate, totalPlayTimeSeconds }`; slug from `ownedGameProducts.items[].product.gameSlug`. Jeshibu/PlayniteExtensions `EaWebsite.cs`, `EaLibraryDataGatherer.cs` (one slug per request).
* **Heroic**: `store/timestamp.json`, `totalPlayed` in minutes (`backend/launcher.ts`). **Lutris**: `playtimeSeconds` (new) or `playtime` = `str(timedelta)` in `--list-games --json` (`lutris/gui/application.py`).
* **Not possible now**: Ubisoft (no sign-in in Hex, section 5), Battle.net, Riot, Rockstar and Amazon (no source found). 
* **Xbox, possible but not done**: `GET titlehub.xboxlive.com/users/xuid(<xuid>)/titles/titlehistory/decoration/detail` (`pfn`, `titleId`), then `POST userstats.xboxlive.com/batch` with the statistic `MinutesPlayed` per title (Playnite `XboxAccountClient.cs`; empty for some accounts by its own comment). The token of the friends sign-in may do, but Settings tells the user that sign-in is used only for friends: the owner has to decide first.

## 11. Writing, inviting and joining

Read 2026-12-23. No request was made with an account. **C** = confirmed in the source named, **A** = assumed (no document says it, or the page refused to be read and only a search extract was seen).

**No platform offers a third-party desktop launcher a documented way to read or send a friend's messages, or to receive or send its game invitations.** So Hex prepares, the user sends.

| Platform | Read / send messages | Receive an invitation | Send an invitation | Join a friend |
|---|---|---|---|---|
| Steam | No. The Web API has no call to send; `IFriendMessagesService` (read) is listed only as undocumented (C, steamapi.xpaw.me/IFriendMessagesService). `steam://friends/message/<id>` opens the client's chat (A, Valve wiki by search extract) | No | Only a running game for its own appid (`ISteamFriends::InviteUserToGame`), or the user in the overlay (C, Steamworks docs) | **Yes**: `GetPlayerSummaries` gives `lobbysteamid` for a friend in a joinable lobby (A: seen in wrappers, steamlfg.gitbook.io and Darkened12/steam-api-wrapper, not on Valve's page), `steam://joinlobby/<appid>/<lobby>/<steamid>` is the profile's own "Join game" link (A) |
| Epic | No API. The launcher has had a text chat since December 2025, no link into it is documented (A) | No | Only inside a game with the EOS overlay (C, EOS docs) | No |
| EA | No API; the agreement forbids unauthorised third-party programs (C, ea.com/legal/user-agreement) | No | EA overlay only (A) | No |
| Ubisoft | No API; only expressly permitted use (C, terms) | No | Overlay only (A) | No |
| Battle.net | The public APIs do not expose friends (C, Blizzard API forum) | No | Client only | No |
| Riot | Products must be registered and use supported services; chat is not one (C, developer.riotgames.com/policies/general) | No | Client only | No |
| Xbox | No supported API for others (A) | No: invitations go to the title that owns them, `ms-xbl-<titleid>://` (C, MPSD docs) | Only a registered title through MPSD (C) | No |
| GOG | Galaxy client and game SDK only (C) | No | Overlay only (A) | No |
| Discord | Social SDK: DMs, lobbies, invitations, but only for an approved application, with a sign-in of its own; 100 DMs per 2 h per application before approval. RPC is closed to unapproved apps except testers (C, docs.discord.com) | For the application's own activity only | The same | The same |

**Not shipped, because it endangers the account**: the Steam client protocol (Subscriber Agreement 4.B-4.D: unauthorised third-party software, termination without notice), Epic and Riot XMPP with the launcher's token, the Xbox messaging endpoints (undocumented; the Xbox sign-in in Hex is promised for friends only), Discord with a user token (self-bots are forbidden). Also left out: `gameserverip` of a Steam friend with `steam://connect` (it would send the user to an address a stranger chose).

**Steam Web API terms**: 100,000 calls a day, only data the user asks for, no unsolicited messages (steamcommunity.com/dev/apiterms).

### Can two copies play together
* **PCGamingWiki**, licence CC BY-NC-SA 3.0, named on the page that shows the answer. `action=parse` works without an account; `cargoquery` does not any more. The template `Network/Multiplayer` has `online play`, `crossplay` (true, always on, limited, false, unknown), `crossplay platforms`, `crossplay notes`. By its editing guide crossplay is about **device families**, and a limit to one store or mode has to be entered as `limited` with "<X> version only". So `true` covers all PC stores (a deduction; Epic also requires crossplay between PC stores of multiplayer games since March 2023), and `false` says nothing about two PC stores.
* **Steam's category "Cross-Platform Multiplayer" is not used**: Counter-Strike 2 has it (Windows and Linux), HELLDIVERS 2 and Valheim do not.
* **Coverage**, 45 pages of a mixed library (44 on Steam) read 2026-12-23: an answer other than "unknown" for 43 of 44 with both on Steam, 39 of 44 for Steam with Epic, 29 of 44 for Steam with Xbox. Of these, 11 are "no online play" and a good part of the Epic answers are "not sold there". Measured by `social::together::tests::coverage`.
