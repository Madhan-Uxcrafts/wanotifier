# WANotifier gap study

28 December 2026. Compares WANotifier's signed-in screens (trial account, Advanced plan) and help centre with this app. A plan only; no code was changed.

**Result: this app covers about 20% of WANotifier, counting all 44 screens equally.** Contacts is nearly complete. Broadcasts, templates and the inbox are roughly half done. The parts that make it a *notifier* (API, webhooks, triggered messages) don't exist yet.

The percentages are judgements from comparing features, not measurements.

## Screen by screen

### Content Library

| Screen | Done | WANotifier has | Missing here |
|---|---|---|---|
| Message Templates | 50% | Marketing, utility and authentication; header, body, footer; up to 10 buttons; fetch from Meta; ready-made library; AI writer | Image, video and document headers; limited-time offer, catalog, Flow and carousel types; copy-code button; library; AI writer |
| Flows | 0% | Sync forms made in Meta, send them, read the answers | Everything |
| Quick Replies | 0% | Saved answers with a shortcut, used in the inbox | Everything |
| Product Catalog | 0% | Products synced from Meta | Everything |

### Contacts

| Screen | Done | WANotifier has | Missing here |
|---|---|---|---|
| Contacts | 90% | Photo, names, phone, status, lists, tags, attributes, filters, 9 bulk actions, send a template | Small differences only |
| Lists | 95% | Create, edit, delete, counts | – |
| Tags | 95% | Create, edit, delete, counts | – |
| Smart Segments | 90% | Rules on lists, tags and attributes | – |
| Import / Export | 90% | CSV with column mapping, history, export by list | The Contacts API it links to |

### Notifications

| Screen | Done | WANotifier has | Missing here |
|---|---|---|---|
| Bulk broadcast | 50% | Lists or segments; include or exclude tags; send now or schedule; up to 3 timed retries; tag contacts by sent, delivered, read or failed; unsubscribe on failure; summary report by email and WhatsApp; variables from any contact field with a fallback | Scheduling, tag filters, timed retries, tagging by result, unsubscribe on failure, summary report. Variables only accept `{name}` and `{phone}` |
| Transactional / API | 0% | A unique URL per notification; an incoming request picks the recipient and fills the template; optional delay and conditions; can also go to a fixed contact or list | Everything |

### Automations

| Screen | Done | WANotifier has | Missing here |
|---|---|---|---|
| Basic Automations | 20% | Greeting, delay in response, unsubscribe, re-subscribe, out of office (hours per day). Each has a switch, message and report | Only STOP and START work here, with fixed words and no reply. The other three are missing |
| Auto-replies | 35% | Several keywords per rule; 12 reply types (text, template, image, video, audio, document, buttons, list, Flow, location, URL button, carousel); run counts | One keyword per rule, text only, no counts |
| AI Agent | 0% | Uses Meta's Business Agent. Meta decides which numbers qualify; the trial number does not | Everything |
| Bots | 0% | Drag-and-drop canvas: 5 triggers, 11 actions, 3 conditions | Everything |
| Drip Sequences | 0% | Start and stop rules, repeat option, timed template steps, allowed days and hours | Everything |

### Integrations

| Screen | Done | WANotifier has | Missing here |
|---|---|---|---|
| API | 0% | API key with Contacts, Notification and Messaging APIs | Everything |
| Webhooks | 0% | Sends message received, contact created and contact updated to your URL; signed; retried; log | Everything |
| Connectors | 0% | Zapier, Make, Pabbly, Integrately, n8n, Google Sheets, WooCommerce, WordPress and 9 form plugins | Everything. All depend on the API |

### Analytics & Reports

| Screen | Done | WANotifier has |
|---|---|---|
| Notifications | 50% | Results per broadcast. This app shows counts and the latest 100 messages, with no export |
| WhatsApp API Usage | 0% | Conversations, messages and approximate charges for a date range |
| Message Templates | 0% | Amount spent, cost per delivery, funnel, button clicks |
| Team Performance | 0% | Messages, chats handled, average reply time, reassignments, busiest hours |
| Flows, Basic Automations, Auto-replies, AI Agent, Bots, Drips (6 screens) | 0% | A log or summary of what each one did |

### Inbox

| Screen | Done | WANotifier has | Missing here |
|---|---|---|---|
| Inbox | 55% | All, active and closed; searches contacts and messages; filters by unread, ad leads, list and assignee; quick replies; interactive messages | Media in both directions (incoming photos appear as `[image]`), message search, list filter, quick replies, interactive messages |

### Settings and account

| Screen | Done | WANotifier has | Missing here |
|---|---|---|---|
| Dashboard | 40% | Guided setup and checklist | Setup guide. This app's dashboard has figures instead |
| Manage Team | 65% | Invites, Manager and Agent roles, teams, choice of which chats agents see, handing over chats when removing someone | Teams, chat visibility, handing over chats |
| WhatsApp numbers | 35% | Several numbers per account, connected through Meta's guided signup | One number per company, set up by pasting keys |
| My Account | 15% | Profile, timezone, change password, two-factor sign-in | Only password reset exists |
| Business profile | 0% | Photo, about, address, display name, username | Everything |
| Inbox settings | 0% | Read receipts, auto-save contacts, round-robin assignment | Everything |
| Email notifications | 0% | Email about unread messages | Everything |
| Click to WhatsApp Ads | 0% | List and tags for ad leads; lead and purchase tracking | Everything |
| Catalog settings, Tools, Alerts, Subscriptions, Payment methods, Refer and earn (6 screens) | 0% | As named | Everything |

**How 20% is worked out:** the scores add up to 875 across 44 screens, which is 19.9%. The 44 are the rows above, with grouped rows counted by the number of screens shown.

### What this app has that I did not see there

- A super admin area to see, suspend and limit companies.
- A per-company daily limit on template messages.

## Build plan

Sizes compare the phases with each other: S small, M medium, L large.

| # | Phase | Size | Contents |
|---|---|---|---|
| 0 | Real WhatsApp test | S | Connect a real number, then send, receive and submit a template. Nothing has ever gone through Meta |
| 1 | Notifier core | L | API keys; triggered notifications with their own URL; variable mapping with fallbacks; scheduled broadcasts; include or exclude tags; timed retries; tag by result; Contacts and Messaging APIs; outgoing webhooks with a log |
| 2 | Media and message types | L | File storage; media in templates and inbox; reply buttons, lists and URL buttons; copy-code button; quick replies |
| 3 | Automations | M | The five basic automations; several keywords and all message types in auto-replies; a log of every run |
| 4 | Inbox and team | M | Teams; round-robin; chat visibility; filters and message search; unread emails; team performance |
| 5 | Drip sequences | M | Start and stop rules, timed steps, allowed days and hours |
| 6 | Chatbot builder | L | Canvas, triggers, actions, conditions, sessions, human takeover |
| 7 | Reports | M | API usage and cost, template performance, broadcast export |
| 8 | Selling it | L | Meta's guided signup, several numbers, plans and payments, account page, two-factor sign-in |
| 9 | Extras | L | Flows, ads tracking, carousels, catalog, connectors, AI agent, mobile app |

### Why this order

- Phase 1 is the main purpose of the product, and Zapier, WordPress and WooCommerce all need its API.
- Phase 2 comes before automations because auto-replies, bots, the inbox and the API all send the same message types. Building those once avoids doing it four times.
- Phase 3's run log and phase 5's timers are both reused by the chatbot builder.
- Move phase 8 earlier if you want paying customers soon. Meta has to approve your business and app before guided signup works, so apply well ahead.

### Do differently from WANotifier

- Send API keys in a header. WANotifier puts the key in the web address, where it can end up in logs.
- Build the same functions with your own name, wording and design. Don't copy their logo, text, help articles or template library.

## Decisions for you

1. **Decided on 28 December 2026: one number per company.** WANotifier attaches everything to a number. Here everything belongs to a company, and someone who needs a second number adds a second company.
2. **Your own team's tool, or a product you sell?** If it's only for your team, most of phase 8 can be dropped.
3. **Which extras matter?** Phase 9 is large, and several items depend on Meta's approval.

## What I could not check

- The trial account has no templates, broadcasts or chats, so I did not see an open chat, a finished broadcast's report, or filled-in charts.
- The settings inside each chatbot step, and the API key page.
- The mobile apps.
- Lists, Tags, and the Flows, Basic Automations and Drip reports were not opened this time. Lists and Tags are scored from the menus and options seen on the Contacts page.
