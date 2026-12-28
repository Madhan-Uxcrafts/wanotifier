# Deploying WA Notifier

This guide puts the app on one Linux server (Ubuntu or Debian) with PostgreSQL, nginx and systemd. At the end there are notes for [Laravel Cloud](#laravel-cloud) and for [several servers](#several-servers).

The examples use the address `app.example.com`, the folder `/srv/wanotifier` and a system user called `wanotifier`. Replace the address with your own.

## What runs in production

| Part | Command | Without it |
| --- | --- | --- |
| Web server | `wanotifier` | The site and Meta's webhooks don't answer. |
| Queue worker | `wanotifier queue:work --queue=default,broadcasts,webhooks --concurrency=10` | No messages, broadcasts, webhooks or contact imports are processed. |
| Scheduler | `wanotifier schedule:run`, every minute | Scheduled broadcasts, retries, sequences, slow replies, chatbot pauses and summary emails never go out. |

All three are the same program, and share one database and one `storage/` folder.

## Before you start

You need:

- A domain name that points to the server. Meta only sends webhooks to a public HTTPS address.
- PostgreSQL. CI tests against version 18.
- Rust 1.99 or newer, and Node.js 24.11 or newer (22.18 or newer in the 22 series also works), on the machine that builds the app.
- A [Resend](https://resend.com) API key and a sending domain verified there. The app can't send through SMTP, and Amazon SES needs the `ses` feature added to `laravel-rust` in `Cargo.toml`.

### Trust nginx in the code first

nginx handles HTTPS and passes requests on to the app over plain HTTP. **The app doesn't trust any proxy yet**, so behind nginx it would:

- show `http://` addresses, including the webhook address that you give to Meta and links in some emails;
- see every visitor as `127.0.0.1`, so all visitors would share the limits on signing up and resetting passwords.

Before the first deploy, add this line to `with_middleware` in `src/app.rs`, then commit it:

```rust
.with_middleware(|middleware, _| {
    middleware.trust_proxies(["127.0.0.1"]);
    // ...the existing lines stay as they are
})
```

If a CDN such as Cloudflare sits in front of nginx, list its networks as well. Laravel Cloud doesn't need this change.

## First deploy

### 1. Prepare the server

Install the packages, then Rust and Node.js for the user who builds the app:

```bash
sudo apt update
```

```bash
sudo apt install -y git rsync build-essential pkg-config cmake postgresql nginx certbot python3-certbot-nginx
```

Create the user and the folders:

```bash
sudo useradd --system --home-dir /srv/wanotifier --shell /usr/sbin/nologin wanotifier
```

```bash
sudo mkdir -p /srv/wanotifier/storage/app /srv/wanotifier/storage/logs /srv/wanotifier/resources
```

```bash
sudo chown -R wanotifier:wanotifier /srv/wanotifier
```

### 2. Create the database

The first command asks for a password for the new database user:

```bash
sudo -u postgres createuser --pwprompt wanotifier
```

```bash
sudo -u postgres createdb --owner=wanotifier wanotifier
```

The migrations turn on the `pg_trgm` extension when the server offers it, which speeds up inbox search. Search also works without it.

### 3. Build

In your own home folder on the server:

```bash
git clone https://github.com/Madhan-Uxcrafts/wanotifier.git ~/wanotifier
```

```bash
cd ~/wanotifier && npm ci && npm run build && cargo build --release --locked
```

The program is written to `target/release/wanotifier`. You can also build on another machine, if it has the same processor type and the same or an older Linux release. A build from a Mac doesn't run on Linux.

### 4. Install the files

The program contains the migrations, but reads `public/` and `resources/views/` from its folder while it runs:

```bash
cd ~/wanotifier && sudo install -o wanotifier -g wanotifier -m 755 target/release/wanotifier /srv/wanotifier/wanotifier
```

```bash
cd ~/wanotifier && sudo rsync -a --delete --exclude=hot --chown=wanotifier:wanotifier public/ /srv/wanotifier/public/
```

```bash
cd ~/wanotifier && sudo rsync -a --delete --chown=wanotifier:wanotifier resources/views/ /srv/wanotifier/resources/views/
```

Never copy `public/hot`. It only exists while `npm run dev` runs, and makes pages look for the development server.

### 5. Configure

Generate a key. Use a new one, not the key from your own machine:

```bash
/srv/wanotifier/wanotifier key:generate --show
```

Create the settings file:

```bash
sudo -u wanotifier nano /srv/wanotifier/.env
```

```ini
APP_NAME="WA Notifier"
APP_ENV=production
APP_DEBUG=false
APP_KEY=base64:the-key-you-generated
APP_URL=https://app.example.com

LOG_CHANNEL=stderr
LOG_LEVEL=info

SERVER_HOST=127.0.0.1
SERVER_PORT=8000

DB_CONNECTION=postgres
DATABASE_URL='postgres://wanotifier:your-password@127.0.0.1/wanotifier'

SESSION_DRIVER=database
CACHE_STORE=database
QUEUE_CONNECTION=database
FILESYSTEM_DISK=local
BROADCAST_CONNECTION=log

MAIL_MAILER=resend
MAIL_FROM_ADDRESS=hello@example.com
MAIL_FROM_NAME="${APP_NAME}"
RESEND_API_KEY=your-resend-key

WHATSAPP_BROADCASTS_PER_SECOND=10
```

```bash
sudo chmod 600 /srv/wanotifier/.env
```

Things to know:

- **Back up `APP_KEY`** somewhere safe, apart from the database backups. WhatsApp access tokens, app secrets, webhook secrets and chatbot drafts are encrypted with it, and can't be read without it.
- `APP_URL` must be the real address. In production the app only answers for that host and its subdomains, and others get a `400`.
- Keep `APP_DEBUG=false`. Debug pages show private details to anyone.
- `CACHE_STORE` must be `database` or `redis`, never `memory`, because the worker and the scheduler share locks through it.
- Characters such as `@`, `/` or `#` in the database password must be percent-encoded in `DATABASE_URL`.
- WhatsApp credentials don't go here. Each company enters its own on the WhatsApp page.

### 6. Create the tables

Run the app's commands from its folder, because that is where it reads `.env`:

```bash
sudo -u wanotifier sh -c 'cd /srv/wanotifier && ./wanotifier migrate --force'
```

### 7. Start the services

`/etc/systemd/system/wanotifier-web.service`:

```ini
[Unit]
Description=WA Notifier web server
After=network-online.target postgresql.service
Wants=network-online.target

[Service]
User=wanotifier
WorkingDirectory=/srv/wanotifier
ExecStart=/srv/wanotifier/wanotifier
Restart=always
RestartSec=2
TimeoutStopSec=30

[Install]
WantedBy=multi-user.target
```

`/etc/systemd/system/wanotifier-worker.service`:

```ini
[Unit]
Description=WA Notifier queue worker
After=network-online.target postgresql.service
Wants=network-online.target

[Service]
User=wanotifier
WorkingDirectory=/srv/wanotifier
ExecStart=/srv/wanotifier/wanotifier queue:work --queue=default,broadcasts,webhooks --concurrency=10
Restart=always
RestartSec=2
# A contact import may take 30 minutes, and the worker finishes its jobs before it stops.
TimeoutStopSec=3660

[Install]
WantedBy=multi-user.target
```

Keep `default` first in `--queue`, so that replies and emails go ahead of broadcasts. Without `--queue`, broadcasts and webhooks are never sent.

`/etc/cron.d/wanotifier`, for the scheduler:

```
* * * * * wanotifier cd /srv/wanotifier && ./wanotifier schedule:run >> storage/logs/schedule.log 2>&1
```

Start everything:

```bash
sudo systemctl daemon-reload
```

```bash
sudo systemctl enable --now wanotifier-web wanotifier-worker
```

```bash
curl -i -H 'Host: app.example.com' http://127.0.0.1:8000/up
```

The last command should answer `200`.

### 8. Set up nginx and HTTPS

`/etc/nginx/sites-available/wanotifier`:

```nginx
server {
    listen 80;
    server_name app.example.com;

    # Members may upload files of up to 100 MB...
    client_max_body_size 101m;

    location / {
        proxy_pass http://127.0.0.1:8000;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
```

```bash
sudo ln -s /etc/nginx/sites-available/wanotifier /etc/nginx/sites-enabled/wanotifier
```

```bash
sudo nginx -t && sudo systemctl reload nginx
```

```bash
sudo certbot --nginx --redirect -d app.example.com
```

Certbot gets the certificate, adds HTTPS to this file and renews it by itself. Only ports 80, 443 and SSH should be open to the internet, not 8000 or 5432.

### 9. Create your admin login

This asks for a name and a password, and gives access to every company at `/admin`:

```bash
sudo -u wanotifier sh -c 'cd /srv/wanotifier && ./wanotifier users:super-admin you@example.com'
```

Companies can sign up themselves at `/register`, or you can create one with its owner:

```bash
sudo -u wanotifier sh -c 'cd /srv/wanotifier && ./wanotifier users:create "Asha Rao" asha@example.com "Acme Traders"'
```

Each company may send 1,000 template messages in any 24 hours. Raise that with `companies:limit <company-address> <messages>`, but not above the limit Meta gives the company's number.

### 10. Connect WhatsApp

The owner of each company does this once:

1. On the company's WhatsApp page, enter the phone number ID, business account ID, app ID, access token and app secret from the Meta app. Use a permanent access token, as temporary ones expire. The app checks them with Meta when you save.
2. The page then shows a webhook address and a verify token. The address must start with `https://`. If it starts with `http://`, see [Trust nginx in the code first](#trust-nginx-in-the-code-first).
3. In the Meta app, under WhatsApp, Configuration, enter both and subscribe to `messages` and `message_template_status_update`.

## Check that it works

- `https://app.example.com/up` answers `200`.
- Signing up sends a verification email, whose link starts with `https://`.
- `sudo systemctl status wanotifier-web wanotifier-worker` shows both as running.
- `/srv/wanotifier/storage/logs/schedule.log` gets new lines every minute.
- A message sent to the company's number appears in the inbox, and a reply arrives on the phone.

## Deploying a new version

Back up the database first. Then build the new version while the old one keeps running:

```bash
cd ~/wanotifier && git pull --ff-only && npm ci && npm run build && cargo build --release --locked
```

Repeat [step 4](#4-install-the-files) to install the files, then update the tables and restart:

```bash
sudo -u wanotifier sh -c 'cd /srv/wanotifier && ./wanotifier migrate --force'
```

```bash
sudo systemctl restart wanotifier-web
```

```bash
sudo systemctl restart --no-block wanotifier-worker
```

The worker must restart too, or it keeps running the old version. It finishes its current jobs first, so this can take a while during a large contact import. The scheduler uses the new version from the next minute on.

### Going back

Check out the previous commit, build it, and repeat step 4 and the restarts. Migrations only go forward, so going back doesn't undo changes to the tables. If the old version can't work with the new tables, restore the backup from before the deploy. That loses everything received since then.

## Backups

Back up these three, and try restoring them once:

- The database: `sudo -u postgres pg_dump -Fc wanotifier > wanotifier.dump`
- `/srv/wanotifier/storage/app`, which holds media, contact pictures and files waiting to be imported.
- `/srv/wanotifier/.env`, above all `APP_KEY`. Store it apart from the other two.

## Looking after it

| To | Run |
| --- | --- |
| Read the web server's log | `sudo journalctl -u wanotifier-web -f` |
| Read the worker's log | `sudo journalctl -u wanotifier-worker -f` |
| List failed jobs | `./wanotifier queue:failed` |
| See which migrations have run | `./wanotifier migrate:status` |
| See the scheduled tasks | `./wanotifier schedule:list` |

Run the `./wanotifier` commands as the `wanotifier` user from `/srv/wanotifier`, as in step 6. Look at why a job failed before you retry it with `queue:retry`, since a retried message really goes out.

Never run `migrate:fresh` in production. It deletes every table.

## When something is wrong

| Problem | Likely cause |
| --- | --- |
| Every page answers `400` | The address isn't the one in `APP_URL`, or nginx doesn't pass on `Host`. |
| `502` from nginx | The web server isn't running. Read its log. |
| Pages are blank | `public/build` is missing or old, or `public/hot` was copied. |
| Broadcasts stay queued | The worker isn't running, or its `--queue` leaves out `broadcasts`. |
| Scheduled broadcasts don't start | The cron entry is missing or fails. Read `schedule.log`. |
| No emails arrive | `MAIL_MAILER` is still `log`, or the sending domain isn't verified in Resend. |
| Meta can't verify the webhook | The address isn't public HTTPS, or the verify token differs. |
| Incoming messages get `401` | The app secret on the WhatsApp page isn't the Meta app's. |
| WhatsApp credentials can't be read | `APP_KEY` changed. Put the old key back, or list it in `APP_PREVIOUS_KEYS`. |

## Laravel Cloud

[Laravel Cloud](https://laravel.com/cloud) replaces the server, nginx, systemd and cron. This setup follows the framework's documentation and hasn't been tried with this app.

- **Build commands:** `cargo build --release` and `npm ci && npm run build`
- **Deploy command:** `wanotifier migrate --force`
- **Database:** attach a Postgres database.
- **Queues:** set `QUEUE_CONNECTION=cloud` and make sure the managed queues cover `default`, `broadcasts` and `webhooks`.
- **Scheduler:** turn on the Scheduler toggle.
- **Files:** attach a private bucket as the default disk, and a public bucket named `public` for contact pictures. Files on Cloud's own disk are lost at each deploy.
- **Settings:** add `CACHE_STORE=database` and the mail settings from step 5.

## Several servers

- All servers need the same `.env`, above all the same `APP_KEY`.
- All servers need the same files in `storage/app`, through a shared network folder. S3 storage needs the `s3` feature in `Cargo.toml`, and a `public` disk set up for contact pictures.
- Run `migrate` on only one server for each deploy.
- Workers and the scheduler may run on every server. Each job and each scheduled task is still picked up only once.
- Trust the load balancer's address, not only `127.0.0.1`, in `src/app.rs`.
