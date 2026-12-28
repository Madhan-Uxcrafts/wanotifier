<p align="center"><a href="https://laravel.com" target="_blank"><img src="https://raw.githubusercontent.com/laravel/art/master/logo-lockup/5%20SVG/2%20CMYK/1%20Full%20Color/laravel-logolockup-cmyk-red.svg" width="400" alt="Laravel Logo"></a></p>

## Running in production

- **Database:** use PostgreSQL. Set `DB_CONNECTION=postgres` and `DATABASE_URL`, then run `migrate`. SQLite is fine for local development.
- **Upgrading:** `migrate` moves the data of a database from before companies existed into one company, called “My company” at `/my-company`. The first user becomes its owner and the others its admins. That owner then connects WhatsApp again on the WhatsApp page.
- **New customers:** people can sign up themselves, or run `users:create <name> <email> <company-name>`. To add someone to an existing company, use its address with `--join`: `users:create <name> <email> <company-address> --join`.
- **Worker:** run `queue:work --queue=default,broadcasts,webhooks --concurrency=10`. Without `--queue`, broadcasts and webhooks are never sent. Listing `default` first lets replies and emails go ahead of them.
- **Scheduler:** add a cron entry that runs `schedule:run` every minute: `* * * * * cd /path/to/the-app && ./the-app schedule:run`. Without it, scheduled broadcasts, retries of failed messages, slow replies, sequence messages, summary emails and emails about unread chats never go out. Chatbots need it too, to end their pauses and to give up on questions without an answer. It is safe on several servers at once, as each broadcast is launched only once and each sequence message is sent only once. After downtime, broadcasts that were due start on the next run.
- **Cache:** set `CACHE_STORE` to `database` or `redis`, never `memory`, so that the workers and schedulers share their locks.
- **Email:** set `MAIL_MAILER` to `resend` or `ses`. The default only writes emails to the log, so nobody could verify an address or accept an invitation.
- **Sending limits:** each company may send 1,000 template messages in any 24 hours. Change that with `companies:limit <company-address> <messages>`, and keep it within the limit Meta gives the company's number.

## About Laravel

Laravel for Rust is a full-stack web framework built for ambitious applications. We believe building software should be a productive, rewarding experience from day one. Laravel gives you everything you need out of the box by handling the foundational pieces of modern web development, such as:

- [Simple, fast routing engine](https://laravel.com/rust/docs/routing).
- Modern frontends in React or Vue with [Inertia](https://laravel.com/rust/docs/inertia).
- Expressive [request validation](https://laravel.com/rust/docs/validation).
- Multiple back-ends for [session](https://laravel.com/rust/docs/session) and [cache](https://laravel.com/rust/docs/cache) storage.
- Expressive, intuitive [database ORM](https://laravel.com/rust/docs/models).
- Database agnostic [schema migrations](https://laravel.com/rust/docs/migrations).
- [Robust background job processing](https://laravel.com/rust/docs/queues).
- [Concurrent task management](https://laravel.com/rust/docs/tasks).
- [Durable, fault-tolerant workflows](https://laravel.com/rust/docs/workflows).
- [Real-time event broadcasting](https://laravel.com/rust/docs/broadcasting).

Laravel is accessible, powerful, and provides tools required for large, robust applications.

## Learning Laravel

Laravel for Rust has extensive and thorough [documentation](https://laravel.com/rust/docs), making it a breeze to get started with the framework. If you're new to Laravel for Rust, start with the [installation guide](https://laravel.com/rust/docs/installation).

## Contributing

We welcome bug reports and feature ideas as [issues](https://github.com/laravel/rust/issues). This repository doesn't accept pull requests from outside contributors. Instead, once the Laravel team approves an issue, an agent makes the change and opens the pull request. To learn what makes a good issue and what happens after you open one, check out the [contribution guide](CONTRIBUTING.md).

## Code of Conduct

In order to ensure that the Laravel community is welcoming to all, please review and abide by the [Code of Conduct](https://laravel.com/docs/contributions#code-of-conduct).

## Security Vulnerabilities

Please review [our security policy](https://github.com/laravel/rust/security/policy) on how to report security vulnerabilities.

## License

Laravel for Rust is open-sourced software licensed under the [MIT license](https://opensource.org/licenses/MIT).
