# Accounts & local-first sync

Sol stays a **local-first** desktop app: every edit is written to
`<data dir>/store.json` first, typing never waits for the network, and Sol works fully offline
without signing in. An optional **Ocean** account turns on cloud sync between Sol devices through a
separate **Laravel for Rust** backend and an external PostgreSQL database.

The backend lives **outside this repository**, in the sibling directory
`../sol-backend` (`/home/exeis10/Work/Code/rust/sol-backend` on the development machine). Its
`README.md` contains the complete API reference, schema notes and deployment checklist.

## Using it in Sol

1. Click **Sign in to sync** at the bottom of the sidebar (or open **Settings → Account** and press
   **Sign in**). Settings keeps only a compact account card; the full experience lives in the
   dedicated **Account** window.
2. The Account window offers one clear action: **Continue with Ocean**. Sol creates a PKCE verifier
   + state locally, asks the backend for an Ocean sign-in URL and opens it in your default browser.
3. Sign in / approve in Ocean. Ocean returns to the backend, which provisions or refreshes your
   local account and redirects the browser to `sol://auth/callback?code=…&state=…`.
4. While you finish in the browser, the window shows **Check your browser** with **Open browser
   again** / **Cancel**. Sol validates `state`, exchanges the one-time code + PKCE verifier at
   `/api/auth/token`, stores the device token and starts syncing.
5. The Account window then shows your profile (Ocean photo when available, name, email, Ocean
   badge), a friendly sync card (**All caught up**, **Syncing…**, **Sync paused** or **Waiting to
   sync**) with **Sync now**, and a **Devices** list. You can sign out another device, **Sign out
   other devices**, or **Sign out** this device. Profile photos are fetched in the background from
   the Ocean `avatar_url` (R2/S3-compatible HTTPS image links, max 2 MB) with no credentials sent;
   initials appear while loading or when there is no photo. The photo refreshes on the next Ocean
   sign-in.
6. Sol opens an authenticated WebSocket to `/api/ws` for live push (sync hints, notifications,
   shares, comments and collaborative edits) and still syncs automatically after sign-in and on a
   fallback timer: **every 30 seconds** when the socket is offline and **every 2 minutes** while it
   is connected (plus immediate sync after another device's push). The sidebar account row shows
   the live state (`Synced 4 min ago`, `Syncing…`, `Sync paused`, or `Sign in to sync`). Transient
   failures keep you signed in and preserve local edits; an expired session signs the device out
   locally and asks you to sign in again.

Everything in the UI is written for non-technical users: no sync-server addresses, HTTP codes, raw
connection errors or implementation explanations are shown. Technical failures are mapped to short
messages such as “Can’t reach sync right now. Check your internet connection and try again.” or
“Your session ended. Sign in again to keep syncing.”

**Sync server URL:** official release builds bake in `https://sol-backend.kprsoftware.com` at
compile time via `SOL_DEFAULT_BACKEND_URL` (set by the CI and Release workflows), so end users need
no setup. `SOL_BACKEND_URL` is an optional runtime override (and `sync.backend_override` in
tests); local/dev builds without the compile-time value default to `http://127.0.0.1:8000`. For a
production-like local backend:

```sh
cd ../sol-backend
cp .env.example .env    # set DATABASE_URL, Ocean client id/secret/base URL, APP_URL
cargo run -- key:generate
cargo run -- migrate --force
cargo run -- serve --host 127.0.0.1 --port 8000
```

Then register `sol://auth/callback` in `AUTH_ALLOWED_REDIRECT_URIS` (default) and register the web
client in Ocean with redirect URI `http://localhost:8000/auth/ocean/callback`
(`OCEAN_REDIRECT_URI`).

### Local development without real Ocean credentials

To try the full sign-in/sync/sharing flow locally without registering a real Ocean OAuth client,
the backend includes a **development-only Ocean stub** at
`../sol-backend/scripts/dev-ocean.py`. Its browser page offers two demo profiles — **Alex Morgan**
(`alex@example.com`) and **Sam Rivera** (`sam@example.com`), each with a sample avatar — so two
Sol profiles or devices on one computer can share pages and edit live. Set `DEV_OCEAN_AUTO=1` to
auto-approve Alex for scripted runs. Configure the backend `.env` for local testing:

```ini
APP_URL=http://127.0.0.1:8000
OCEAN_BASE_URL=http://127.0.0.1:19090
OCEAN_CLIENT_ID=sol-local-client
OCEAN_CLIENT_SECRET=sol-local-secret
OCEAN_REDIRECT_URI=http://127.0.0.1:8000/auth/ocean/callback
```

Then run `python3 scripts/dev-ocean.py` alongside the backend server. This stub implements only the
OAuth endpoints Sol needs and must never be used in production. To test with two accounts on one
Linux desktop, launch a second Sol profile with a separate data directory (for example
`XDG_DATA_HOME=/tmp/sol-sam ~/.local/bin/sol`).

## Sharing pages, groups, to-dos & alarms

Signed-in accounts can invite other internal Sol accounts to pages, page groups, to-dos, to-do
groups, calendar events, alarms and alarm groups. Only existing Sol accounts can be invited:

1. Open any of your own pages and press the **Share** icon in its toolbar, press **Share…** in the
   event or alarm editor, or press the **Share** icon on a page group, to-do row, to-do group,
   calendar event, alarm row or alarm group. Type a name or email and pick one of the matching Sol
   accounts from the suggestions, choose a permission — **View only**, **Can edit** (the default;
   delete stays off), or **Can edit & delete** — and press **Send invite**. Calendar events are
   always **View only**; alarms and alarm groups have **no permission levels** and are always
   collaborative. Unknown email addresses are rejected with *No Sol account matches that person.*
   and nothing is stored.
2. Sending an invite creates a **pending** invitation carrying its permission. The owner's dialog
   lists the person as *Invitation pending* with a permission pill and a **Cancel invitation**
   action; clicking the permission pill cycles View only → Can edit → Can edit & delete (and
   updates it server-side for pending or accepted shares). The recipient sees an **Invitations**
   section in the sidebar with **Accept** and **Decline** buttons, the sender's name, page count
   for groups and the permission. Nothing appears under **Shared with me** and no collaborative
   endpoint grants access until the recipient presses **Accept**. Declining removes the invitation.
3. **Pages** dialog: once accepted, **View only** opens the page in Preview without Edit mode or
   the body editor, **Can edit** allows collaborative editing without delete, and **Can edit &
   delete** adds the Delete button. **Group** dialog: the permission applies to **every page in the
   group**, including pages added later; moving a page out removes group-based access. When both a
   page share and a group share exist, the higher permission wins. The owner can change or revoke
   permissions at any time from the same dialog.
4. Recipients see **Shared with me** in the sidebar with accepted shared groups (and their pages)
   plus any individually shared pages, attributed to the owner, and a quiet permission label in
   each shared page. Revoked or deleted access disappears and an open shared page closes with a
   calm notice as soon as the workspace push or next refresh arrives.
5. Opening a shared page (or opening your own shared page) starts a live session. A compact
   **Live** avatar cluster in the page header opens a **Who's here** popover listing each person
   and what they are doing (typing/editing the title or body, or viewing) with a clean quoted
   snippet. On the page itself, colored name flags sit on the paragraph/list item being edited with
   subtle tinted rails, true inline selection highlights and colored caret bars; in Edit mode the
   title/body fields show remote selection highlights, caret bars and field flags. Edits and
   presence travel over the backend WebSocket (`/api/ws`) while connected (`0.75s` collaborative
   frames plus immediate page pushes), with the same HTTP collab polling taking over automatically
   if the socket drops or realtime is disabled. View-only members still see live updates and
   appear as viewing, but their presence never advertises typing and the server ignores edit
   pushes from them.
6. **Permissions are enforced server-side.** The owner always has full access. A recipient delete
   succeeds only when their effective permission for that page is `delete`; otherwise the backend
   returns 403. The owner/authorized delete writes a normal sync tombstone on the owner's record
   and removes page shares and presence so all devices and viewers sync the removal. Ordinary sync
   can still only modify the caller's own records.

Sharing metadata is stored in the backend (`resource_shares`) and live presence in
`collab_presences`. Shared pages are not copied into the recipient's `store.json`; their drafts stay
in memory for the open window while the owner's page remains the canonical synced record. Live
edits use a base-checked push per field: if the server text changed since the last poll, the server
returns `conflict_body`/`conflict_title` with the current text and Sol retries its local edit on the
next poll. Presence expires after about 10 seconds without a poll.

### Shared to-dos, alarms & notifications

- **To-dos (`todo` / `todo_group`)** use the same permission model as pages. `/api/shared` returns
  `with_me.todo_groups`, `with_me.todos` (including `shared_via_group`, schedule/reminder fields and
  effective `permission`) and `by_me.todos` / `by_me.todo_groups`. Accepted recipients with edit
  permission patch title/done/priority/schedule/reminder fields through
  `PATCH /api/shared/todos/{id}?owner_user_id=…`, add to-dos to shared groups with
  `POST /api/shared/todo-groups/{group_id}/todos?owner_user_id=…`, and delete only with delete
  permission via `DELETE /api/shared/todos/{id}?owner_user_id=…`. Changes are written to the owner's
  canonical sync record with actor attribution, notify the owner's devices, and push
  `workspace_changed` to collaborators. Shared to-do reminders fire on each recipient device with
  **Complete** / **Snooze 10 min** actions and are deduped per reminder instant.
- **Alarms (`alarm` / `alarm_group`)** have **no permission levels**: any accepted recipient can
  update/enable/disable, snooze/dismiss ringing alarms, edit and add alarms. `/api/shared` returns
  `with_me.alarm_groups`, `with_me.alarms` and `by_me.alarms` / `by_me.alarm_groups`.
  `PATCH /api/shared/alarms/{id}?owner_user_id=…` accepts partial fields plus `action: "dismiss"`
  (clears snooze and switches one-shot alarms off), `action: "snooze"` (sets `snooze_until_ms`
  five minutes ahead) and `action: "set_enabled"`; `POST /api/shared/alarm-groups/{group_id}/alarms?owner_user_id=…`
  adds a new alarm to a shared alarm group. Shared alarms are scheduled on
  recipients' devices exactly like local alarms: they ring with the full-window overlay, show a
  *Shared by …* badge, post the normal actionable alarm system notification, and tray/notification
  Snooze/Dismiss actions write the action back to the shared record.
  `DELETE /api/shared/alarms/{id}?owner_user_id=…` removes a shared alarm.
- **Notifications:** invitations, accept/decline and revocations use the existing inbox for every
  supported kind with kind-aware titles/nouns; adding a to-do or alarm to a shared group creates a
  `shared_item_added` notification for the owner and other accepted group members. Live shared
  items, reminders and ringing alarms also use the existing desktop notification/tray paths.

## MCP server and personal keys

Signed-in accounts can connect an MCP client (OpenCode, Claude, etc.) to the backend's Streamable
HTTP endpoint at `POST /api/mcp` using a personal token created through the Sol app's
**Settings → Enable MCP** panel (or `GET`/`POST /api/mcp/tokens` and
`DELETE /api/mcp/tokens/{id}` with the desktop account token). MCP tokens start with `sol_mcp_`,
are stored only as SHA-256 hashes, are separate from desktop sync tokens, and default to the
read-only `read` scope; the Sol Settings panel creates keys with `read` and `write` for full
assistant workflows. Generating a key shows its secret once with **Copy key**; the panel lists
every key with its access level and a **Revoke** action that takes effect immediately without
signing out desktop devices. Turning **Enable MCP** off hides the panel locally, while existing
keys stay active until revoked.

The endpoint speaks JSON-RPC 2.0 (`initialize`, `notifications/initialized`, `ping`, `tools/list`,
`tools/call`, with batch support) and derives the account solely from the bearer token — never
from client-supplied user ids. Tools cover notes (`list_notes`, `get_note`, `create_note`,
`update_note`, `trash_note`), to-dos (`list_todos`, `create_todo`, `update_todo`, `delete_todo`),
alarms (`list_alarms`, `create_alarm`, `update_alarm`, `delete_alarm`), calendar events
(`list_events`, `create_event`, `update_event`, `delete_event`), groups (`list_groups`,
`create_group`), plus `get_account`, `list_shared` and `list_notifications`. Own-record tools are
filtered by the token account's `user_id`; `list_shared` returns only accepted shares with their
effective permissions and pending invitations addressed to the account, and shared items stay
read-only through MCP. Writes validate and normalize through the same sync schema and write normal
`sync_records`/`sync_changes` rows with device id `mcp`, publishing the usual sync and workspace
realtime hints so desktop Sol devices pick up changes through ordinary `/api/sync`.

## Native calendar

Sol has a native local-first **Calendar** section (sidebar, Ctrl/Cmd+3) with **Month** and
**Upcoming** views (Agenda renamed to Upcoming). It stores personal `CalendarEvent` records in
`store.json` and syncs them as the `calendar_event` kind through the same LWW pipeline and
tombstones as every other record. Events support title, notes, location, start/end times,
all-day/multi-day ranges, five palette tints, repeat (none/daily/weekly/monthly/yearly), one
reminder offset (at start, 5/10/15/30 min, 1 hour, 1 day) and per-occurrence exclusions
(`excluded_ms`). Date buttons open a month date picker; the editor validates title, times,
end-after-start and field sizes. Personal event chips/rows can be dragged to another day in Month
or Upcoming; repeating events prompt **This occurrence / All events** for save, delete and drag.
*This occurrence* splits the occurrence into a standalone non-repeating event (or excludes it from
the series) and stores its start timestamp in `excluded_ms` (capped at 512 entries by the backend
sync validator); *All events* updates the series and shifts existing exclusions with it.

- **Month grid:** Monday-first; up to three entries per day (events and shared events first, then
  dated to-dos, then alarms) with a +N more button and a day overlay. Clicking a day number opens
  the day overlay; the plus button creates an event on that date. Clicking an event opens the
  editor, a to-do jumps to its To-dos editor, and an alarm opens the alarm editor.
- **Upcoming:** chronological list grouped by Today / Tomorrow / full dates, covering the next
  120 days plus any far-future one-shot events.
- **Aggregated dated items:** active to-dos with `due_ms` and enabled alarms at their scheduled
  dates/times (one-shot `once_date`, weekly repeat days, and the legacy next occurrence for
  un-dated one-shots) appear alongside calendar events. Shared events arrive through the shared
  workspace and are marked Shared by the owner.
- **Recurrence & reminders:** occurrences are expanded with local-calendar math (month-end
  clamping, leap years, DST-safe local times via the alarm resolver). Reminders fire once per
  occurrence (all-day events anchor reminders at 09:00 local), update `reminded_for_ms`, show a
  toast and post a desktop notification. Repeating reminders sync through `calendar_event`
  payloads, keeping the last reminded occurrence.
- **ICS import/export:** toolbar buttons export all events to `sol-calendar.ics` (floating local
  dates for all-day `VALUE=DATE` and UTC timestamps for timed events, RRULE, VALARM, CATEGORIES
  color) and import unfolded VEVENT blocks with summary, description, location, date/UTC/floating
  start/end, simple frequency RRULE, VALARM triggers and color categories. Import creates new local
  events (deduping nothing; UIDs are informational) and reports bad/empty files calmly.
- **Event sharing (view only):** signed-in owners share an event from the editor through the normal
  share dialog (`kind = "event"`, resource id = synced `calendar_event` record id). Backend
  shares are forced to `read`; recipients accept invitations in the sidebar and see shared events
  in Month/Upcoming and under **Shared with me** (read-only viewer showing owner/time/location/
  repeat/notes). Owner calendar-event sync changes push `workspace_changed` with
  `reason = "event_updated"` to accepted recipients, and revocation removes the shared copy on the
  next workspace refresh.

## Local data

| File | Contents |
| --- | --- |
| `store.json` | Notes, to-dos, alarms, calendar events, groups and settings — the local-first source of truth. |
| `store.json.bak` | Backup created when `store.json` is corrupt or from a newer schema. |
| `sync.json` | Account session (device token, profile, token expiry), device id, workspace owner, pull cursor, UUID↔local-id mappings, and last known server baseline including tombstones. Written atomically; `0600` permissions on Unix. `sync.json.bak` keeps a corrupt copy. |

`sync.json` is separate from `store.json` so the workspace stays fully usable if the account file is
missing or corrupt. Signing out clears the session/token but keeps the workspace mappings and owner
key so signing back into the same backend account resumes syncing without re-uploading everything
with new ids. Signing into a different account resets the sync metadata; local data stays on disk
and is uploaded to the new account. Backend `DELETE /api/account` removes the server account,
tokens and synced records.

## What syncs

Every entity is addressed by a client-generated UUID (kept in `sync.json`; Sol's local numeric ids
never leave the device) and a kind: `note`, `todo`, `alarm`, `calendar_event`, `page_group`,
`todo_group`, `alarm_group`, and a singleton `settings` record.

- Notes: title, body, pinned, created/updated times, group id, manual order.
- To-dos: title, done, priority, created/completed times, group id, list position.
- Alarms: label, hour/minute, priority, weekly repeat mask, once/start date, monthly day
  (1–31, clamped to shorter months), enabled, snooze instant, created time, group id, list position.
- Calendar events: title, notes, location, start/end times, all-day flag, repeat, reminder offset,
  color, last reminded occurrence, and `excluded_ms` occurrence start timestamps.
- Groups: name, collapsed, created time, list position.
- Settings: theme, alarm volume, muted, open-at-startup, keep-alarms-running-when-closed, to-do
  sort mode.

Relationships use remote group UUIDs. Deletions become tombstones (`deleted: true`, `data: null`).

## How an incremental sync works

1. **Plan (local):** Sol builds a canonical snapshot of the local store, reusing each entity's UUID
   mapping. Compared with the last known `base` records, new/changed entities become upserts and
   entities missing locally become deletes. Each change carries `base_rev` and an `updated_at`
   timestamp anchored to the server clock offset from the previous response. Up to 100 changes go
   in one request; remaining batches follow immediately while automatic sync is on.
2. **First sync for an account:** Sol sends a **pull-only** request (no changes) before uploading.
   If the account already has data and this device is a pristine fresh install (only the Welcome
   page), the local welcome page is replaced by the account's data. If the device has real local
   data, it is merged after the pull and then uploaded. This prevents duplicate Welcome pages on a
   new device while preserving offline work.
3. **Worker (off-blocking):** a background thread calls `POST /api/sync` (and up to 100 follow-up
   pull pages while `has_more` is true) using the same TLS setup as the updater (rustls on
   Linux, Schannel on Windows). UI edits continue on the main thread in the meantime.
4. **Apply (UI thread):** accepted revisions update the baseline; pulled changes from other
   devices are applied to `store.json` (creating local numeric ids through mappings), tombstones
   remove local entities/groups and ungroup orphaned items, conflicts overwrite the local loser
   with the server winner, and note drafts/selection/editors are refreshed safely. Own-device
   entries in the pull log only advance the baseline, so an edit made while the request was in
   flight is never rolled back — it is queued for the next request. Local edits always autosave.
5. **Cursor + state:** `sync.json` stores the new cursor, mappings, baseline and server clock
   offset; `last_sync_ms` drives “Synced 4 min ago”. Next automatic sync is scheduled with a Rune
   logical-clock wake (`WAKE_SYNC`): 30 seconds while the realtime socket is offline, 2 minutes
   while connected, and immediately on a pushed `sync_available` hint or after sign-in. Failures
   retry after 15 seconds while signed in; manual **Sync now** reports the result immediately.

### Conflict policy

The backend serializes sync writes per account with a row lock. For each incoming record:

- It wins when `(updated_at, device_id)` is lexicographically greater than or equal to the stored
  record's tuple. Equal timestamps are broken deterministically by the larger device id.
- Otherwise it is rejected and the current stored record is returned in `conflicts`; Sol replaces
  its local copy with the server winner.
- Deletions compete in the same ordering, so a stale update cannot resurrect a deleted record and
  a newer update can restore one. A stale write cannot overwrite a newer edit.

This is intentionally simple, deterministic last-write-wins per entity — not a CRDT or merge of
concurrent note bodies. Edits to different entities sync independently. Shared pages use the live
collaboration endpoint described above with per-field base checks so remote edits update open
copies in under a second; accepted live edits are written to the same sync records/change log.

### Auth, tokens and security

- Sol is a public OAuth client for the backend: PKCE S256 verifier/challenge stays on the device;
  the backend holds the Ocean client secret and performs the Ocean code exchange server-side.
- Ocean is the default identity provider (`AUTH_PROVIDER=ocean`); accounts are provisioned by
  Ocean identity (`provider`, `provider_user_id`) and profile fields refresh on every sign-in.
- One-time exchange codes are stored hashed with a short expiry and are consumed atomically. API
  bearer tokens are 64-character random strings stored **hashed** (SHA-256) with a 90-day TTL.
- On a 401 Sol tries one `POST /api/auth/refresh` rotation (backend allows refresh for valid tokens
  and up to 30 days after expiry), keeps the rotated token even if the retried request fails, and
  signs out locally if refresh is rejected. In practice a device that syncs at least once every
  ~120 days stays signed in indefinitely; otherwise it asks you to sign in again. Signing out,
  revoking the device, or deleting the account ends it immediately.
- `POST /api/auth/logout` revokes the current token; `logout-all` and session list/revoke endpoints
  exist on the backend. Token rotation/logout/revocation and account deletion also close matching
  WebSocket connections (`signed_out`) on the backend. Sign out in Sol clears the local session
  immediately and best-effort revokes the server token.
- The device token is stored in `sync.json` (owner-only on Unix). It is not stored in `store.json`
  and is never sent anywhere except the configured sync backend.
- Redirect URIs for desktop deep links are allowlisted (`AUTH_ALLOWED_REDIRECT_URIS`, default
  `sol://auth/callback`). Only Ocean credentials in backend environment variables are secret.
- Sharing, collaboration and `/api/ws` require the same bearer token. A share grants page access
  only to its linked Ocean account/email; revoking it removes the recipient's live page
  subscriptions and persisted presence immediately (the next request/poll also returns 403). Only
  the owner can delete a shared page or remove shares. Content is encrypted in transit in production (HTTPS)
  but not end-to-end encrypted on the backend.

### URL scheme registration (`sol://`)

Browser callbacks return to `sol://auth/callback?code=…&state=…`:

- **Windows:** `rune-notify` / Rune register the `sol://` protocol under
  `HKCU\Software\Classes\sol` when Sol starts, and the installer removes it on uninstall. Links
  launch Sol (or hand off via `rune::single_instance` to the running/tray process) and reach
  `on_open_url`, which routes auth callbacks to the pending sign-in and keeps notification clicks
  working as before.
- **Linux:** `scripts/install-linux.sh` and the AppImage desktop entry set `Exec=sol %u` and
  `MimeType=x-scheme-handler/sol;`; the install script also calls
  `xdg-mime default sol.desktop x-scheme-handler/sol`. Re-run the installer (or AppImage
  integration) after upgrading from a build without `%u` to enable callbacks.

## Backend contract (summary)

Full request/response examples, database tables and deployment steps are in
`../sol-backend/README.md`.

| Method | Path | Auth | Purpose |
| --- | --- | --- | --- |
| `GET` | `/api/health`, `/api/auth/providers` | public | Health + provider discovery (`ocean` default). |
| `POST` | `/api/auth/ocean/start` | public | Create sign-in attempt; returns browser `authorize_url`. |
| `GET` | `/auth/ocean/redirect/{attempt}` | public | Redirect browser to Ocean. |
| `GET` | `/auth/ocean/callback` | public | Ocean callback → `sol://auth/callback?code=…&state=…`. |
| `POST` | `/api/auth/token` | public | Exchange one-time code + PKCE verifier for API token. |
| `POST` | `/api/auth/refresh` | bearer | Rotate token (valid or within expiry grace). |
| `GET`/`PATCH`/`DELETE` | `/api/account` | bearer | Profile + sync summary / rename / delete account. |
| `POST` | `/api/auth/logout`, `/api/auth/logout-all` | bearer | Revoke current / all tokens. |
| `GET`/`DELETE` | `/api/auth/sessions[/{id}]` | bearer | List / revoke device sessions. |
| `POST` | `/api/sync` | bearer | Push ≤100 changes, pull up to 500 changes after cursor. |
| `GET` | `/api/sync/status` | bearer | Cursor + live record counts. |
| `GET` | `/api/users/search?q=` | bearer | Search internal Sol accounts by name or email (case-insensitive, up to 8, excludes yourself) for invite suggestions. |
| `GET` | `/api/shares/{kind}/{resource_id}` | bearer | List invitations/access for your `page` or `group`, each with `status` (`pending` or `accepted`) and `permission` (`read`, `edit`, `delete`). |
| `POST` | `/api/shares` | bearer | Invite an existing Sol account to a page/group/event (`{kind, resource_id, email, permission?}`); `permission` defaults to `edit` for pages/groups and is always forced to `read` for events; creates a pending invitation; unknown email or invalid permission → 422. Re-inviting updates the permission. |
| `PATCH` | `/api/shares/{id}` | bearer | Owner-only: change permission on a pending or accepted share (`{permission}` ∈ `read`/`edit`/`delete`). |
| `DELETE` | `/api/shares/{id}` | bearer | Owner-only: cancel a pending invitation or revoke an accepted share. |
| `GET` | `/api/shared` | bearer | Accepted shared-with-me groups/pages/events with effective `permission` (group pages derived automatically; highest of page/group share; shared events read-only), accepted shared-by-me ids, and the caller's pending `invitations` with `permission`. |
| `POST` | `/api/invitations/{id}/accept` | bearer | Recipient-only: accept a pending invitation; access starts now. |
| `POST` | `/api/invitations/{id}/decline` | bearer | Recipient-only: decline and remove a pending invitation. |
| `GET` | `/api/ws?device_id={id}` | bearer (WebSocket upgrade) | Realtime push: notifications, workspace/share changes, comments, sync hints (excluding source device) and collaborative page events. Optional page subscriptions are authorization-checked; revoked shares remove subscriptions immediately. |
| `POST` | `/api/collab/pages/{page_id}` | bearer | Presence + base-checked title/body push (ignored when permission is `read`) + current page (`rev`, `updated_ms`, `can_delete`, `can_edit`, `permission`) and presence response. |
| `DELETE` | `/api/collab/pages/{page_id}?owner_user_id={id}` | bearer | Soft-trash the owner's page (moves to Trash, keeps shares) for the owner or a recipient with effective `delete` permission; add `&permanent=true` (owner only) to write the tombstone and remove shares/presence. |
| `GET` | `/api/history/pages/{owner_user_id}/{page_id}?limit=50` | bearer | Synced page revisions newest-first with `rev`, `updated_at_ms`, `device_id`, `actor_user_id`/`actor_name`, title and body; owner or accepted page/group access (read is enough). |
| `GET`/`POST` | `/api/pages/{owner_user_id}/{page_id}/comments` | bearer | List comments oldest-first or create a comment/reply (`body`, optional `quote`, `parent_comment_id`, `mention_user_ids`); read can view; edit/delete can post; mentions must be collaborators (422 otherwise). |
| `PATCH`/`DELETE` | `/api/comments/{id}` | bearer | Author edit, or author/page-owner delete, with active page access and edit/delete permission. |
| `POST` | `/api/comments/{id}/resolve` | bearer | Page-owner resolve/reopen (`{resolved: bool}`). |
| `GET` | `/api/pages/{owner_user_id}/{page_id}/collaborators` | bearer | Owner + accepted page/group collaborator directory for @mention suggestions. |
| `GET` | `/api/notifications?before=&limit=` | bearer | Caller's notification inbox (mentions, comments, invitations, accepts/declines, revocations) newest-first plus `unread_count`. |
| `POST` | `/api/notifications/{id}/read`, `/api/notifications/read-all` | bearer | Mark one or all of the caller's notifications read. |
| `POST` | `/api/attachments?owner_user_id=&page_id=&name=&id=` | bearer | Raw-body attachment upload (**≤2 MB for every type**, 1 GiB per-owner quota, SHA-256 dedupe, stored in Cloudflare R2, optional client UUID used in page bodies); requires edit/delete permission. |
| `GET`/`DELETE` | `/api/attachments/{id}?owner_user_id=&page_id=` | bearer | Protected download (inline for safe raster images, attachment otherwise, `nosniff`, private cache); unlink/delete allowed for owner or uploader with edit/delete; id accepts numeric id or client UUID. |
| `GET`/`POST` | `/auth/ocean/web/start`, `/api/web/*` | cookie/bearer | Browser/PWA sign-in (`return_to=/app/` allowlisted), HttpOnly session cookie + CSRF header on mutations, workspace snapshot, quick capture, note/todo updates, invitations and notification wrappers. |

Backend persistence: PostgreSQL tables `users`, `auth_identities`, `auth_attempts`, `api_tokens`,
`sync_records` (latest state per `(user_id, kind, record_id)`, including tombstones),
`sync_changes` (append-only change log whose id is the pull cursor; includes nullable
`actor_user_id`), `resource_shares` (page/group invitations and accepted shares by owner, resource,
recipient email/user, `status` and `permission` default `edit`), `collab_presences` (per-device live
presence, pruned after ~10 seconds), `comments`, `comment_mentions`, `notifications`, `attachments`
(SHA-256 deduped bytes in Cloudflare R2, metadata keyed by `storage_key`, optional client UUID), `page_attachments` and
`web_sessions`, with additive migrations `000008`–`000011`. Attachment bytes live in Cloudflare R2
(`R2_ACCOUNT_ID`, `R2_BUCKET`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`), not in PostgreSQL or
the container filesystem.

## Undo, Trash, history, attachments, comments and reminders

- **Undo/redo:** `Ctrl/Cmd+Z`, `Ctrl/Cmd+Shift+Z` and `Ctrl+Y` step through bounded per-change
  record slices (text typing coalesces for a short pause; pins, moves, groups, to-dos, alarms,
  imports and completion of repeating tasks are undoable). Shared editable drafts have their own
  snapshot stack and view-only pages refuse undo/redo with a calm toast. Signing out clears both.
- **Trash & auto-purge:** deleting a page sets `trashed_ms`/`trashed_by` (synced in note payloads)
  instead of removing it; Trash excludes pages from sidebar/search/shared pages/collab, shows
  restore or confirmed permanent delete (owner only, writes a tombstone), and restores to the
  page's group or Ungrouped. Trashed pages older than 30 days are purged on startup; recipients
  with delete permission trash the owner's page and keep the owner's shares so the owner can restore.
- **Page history:** `history.json` next to `store.json` keeps up to 50 local snapshots per page
  (throttled auto-snapshots once per minute, forced snapshots before trash/delete/import/restore
  and a 2 MB budget). The drawer also loads `GET /api/history/pages/...` for synced and shared pages
  (actor names, server revisions, read-only restore hidden). Restoring writes a new revision, is
  undoable, and shared restores go through the base-checked collab push.
- **Attachments:** insert with the paperclip button or file drop; local cache blobs live in
  `<data dir>/attachments/<sha256>` written by `src/attachments.rs` with dedupe, a **2 MB limit for
  every attachment type**, and 7-day local GC for unreferenced blobs (trashed pages count as
  references). Synced pages upload to the backend attachments API using the client UUID in the
  Markdown ref; the backend stores the bytes in **Cloudflare R2** (`R2_BUCKET`, key
  `attachments/<sha256>`) and keeps metadata in PostgreSQL. Shared pages download on demand through
  the backend and cache locally. Preview renders images inline and files as attachment cards.
- **Import/export/PDF:** `src/transfer.rs` handles Markdown frontmatter import, duplicate titles,
  relative-image resolution from filesystem or ZIP (unsafe traversal paths rejected), page `.md` /
  `.zip` exports and `export_all_zip` with grouped pages, shared assets and `workspace.json`.
  `src/pdf.rs` emits a pure-Rust A4 PDF (headings, lists, checklists, quotes, code, rules, image
  placeholders) with built-in fonts.
- **To-dos:** optional `due_ms`, reminder offset/instant/dedupe fields, repeat pattern, series id
  and occurrence due instant sync through todo payloads; completing a repeating task spawns one
  next occurrence; reminders fire actionable desktop notifications (Complete / Snooze 10 min),
  poll/wake while Sol runs and have a Settings toggle.
- **Comments/notifications:** comments are read with any accepted share and written with
  edit/delete; `@` suggestions come from collaborators, mentions are explicit IDs validated by the
  backend. The sidebar bell with unread count and the open comments drawer refresh from WebSocket
  pushes (`notifications_changed`/`comments_changed`) while connected, with 15s/2s polling as the
  offline fallback, and can raise desktop alerts while Sol is hidden in the tray.
  Comments/notifications require an Ocean session; local-only pages need to be synced once to get
  a remote page id.
- **PWA companion:** the sync backend serves an installable mobile-first app at `/app/` with web
  Ocean sign-in (`/auth/ocean/web/start?return_to=/app/`), cookie/CSRF session, offline queue,
  quick capture and note/todo mutations that write normal sync records (device `sol-pwa`) so the
  desktop pulls them like any device. iOS uses Add to Home Screen (no Web Share Target); native
  Rune iOS/Android shells remain a later follow-up after a host-toolchain spike.

## Verification

- Backend (`../sol-backend`): `cargo test` (35 feature tests across
  auth/api/sync/**collab**/realtime/welcome/trash_history/social/attachments/web, including
  trash/history, comments/mentions/notifications, WebSocket push/collab/revocation/group moves/sync
  hints/logout, read-only event sharing updates, attachment permissions/dedupe/GC/quota, web
  auth/session/CSRF and PWA capture syncing to desktop, plus 6 unit tests for R2 SigV4/storage and
  realtime hub controls) and
  `cargo clippy --all-targets -- -D warnings`. The multi-stage Docker image
  was built locally with Podman and smoke-tested against a fresh PostgreSQL database (migrations,
  `/api/health`, `/up`, welcome page + assets, auth providers, 401 on protected routes, non-root
  UID 10001 and graceful shutdown); both Compose files validate.
- Sol unit tests in `src/sync.rs` (PKCE RFC vector, callback parsing, friendly error mapping,
  session list parsing, planning, apply/group/tombstone mapping, order-independent bulk pulls,
  own-device concurrent edit preservation, conflicts, pristine replacement, sync state
  storage/permissions/corruption).
- Headless integration tests in `tests/sync_account.rs` with a mock Sol backend covering the Account
  window (welcome/browser/error states with no technical copy), PKCE sign-in/cancel/state-mismatch,
  profile + device list, signing out other devices, sign-out, first pull then upload, UUID mappings
  + group references, 30-second interval pull, remote edit/tombstone, token refresh, session expiry,
  transient sync failure UI with friendly copy, and local-first preservation of data.
- Mock-backend sharing/invitation/collaboration integration tests in `tests/share_collab.rs`:
  owner searches by name and email with suggestions, unknown accounts are rejected, pending
  invitations can be cancelled by the owner, the recipient declines one invitation and accepts
  another (access starts only after acceptance, and a group brings in every page including pages
  added later), owner dialog refreshes to *Has access*, accepted group and page access can be
  revoked, and live sessions cover presence/typing/cursor snippets, two-way edits into drafts and
  the owner's local store, revoking access while a page is open, and a full permission flow
  (default Can edit without delete, View only preview-only UI, live upgrades to Can edit and Can
  edit & delete, recipient deletion, permission pill cycling).
- `scripts/verify.sh` renders the Account window states (`account`, `account-signin`,
  `account-browser`), the compact Settings account card (`settings-account`), the group Share dialog
  with pending/accepted rows (`sharing`), name/email suggestions (`sharing-search`), sidebar
  Invitations (`invitations`), double-click rearrange controls (`arrange`), drag-and-drop insertion
  feedback (`drag-reorder`), shared Preview (`shared-page`), a view-only shared page
  (`shared-readonly`), the Who's here popover (`shared-people`) and shared Edit mode (`shared-edit`)
  plus the compact Edit toolbar and its Formatting shortcuts sheet (`format-shortcuts`), and the
  native calendar Month (`calendar-dark`), Upcoming (`calendar-upcoming-dark`), light
  (`calendar-light`), event editor (`calendar-editor`), drag highlight (`calendar-drag`), repeat
  scope (`calendar-scope`), command palette (`command-palette`), Quick Capture (`quick-capture`),
  in-page find (`note-find`), global sidebar search (`search`) and Undo toast (`undo-toast`); it
  checks 2201 tree assertions across 52 scenes (64 scene snapshots + 4 flows = 68 PNGs). New scenes:
  `calendar`, `calendar-upcoming`, `calendar-light`, `calendar-editor`, `calendar-drag`,
  `calendar-scope`, `command-palette`, `quick-capture`, `note-find`, `search`, `undo-toast`, `alarm-monthly`, `trash`, `history`,
  `todo-due`, `todo-schedule`, `image-preview`, `comments`, `notifications`, `markdown`,
  `markdown-light` (tables, nested lists, strikethrough and highlighted code) and `update-ready`
  (quiet automatic-update ready banner).
- Calendar coverage also includes `src/calendar.rs` unit tests (occurrence expansion, month-end
  clamping, multi-day all-day, alarm aggregation, reminders, ICS round-trip/error), the
  `calendar_event` sync mapping/apply unit test (including `excluded_ms`) and `tests/calendar.rs`
  headless integration tests (Month/Upcoming, day plus/overlay, validation, date picker,
  repeats/tints, drag/drop and repeat scope edit/move/delete, ICS, reminders and the read-only
  shared-event viewer/share dialog).
- A one-off local compatibility run started the real Laravel for Rust backend (PostgreSQL 18 +
  local Ocean stub), completed Ocean sign-in/PKCE through Sol's `sync` client functions, uploaded,
  edited, pulled across two simulated devices (including group mappings, alarm deletion, list order
  and settings), and verified logout revocation. The backend lives in `AntlersLabs/sol-backend`
  (Docker/Dokploy manifests) and is deployed in production on Dokploy at
  `https://sol-backend.kprsoftware.com`, with Ocean at `https://ocean.kprsoftware.com`; official
  Sol builds bake that backend URL in as their compile-time default.
