import { Link } from '@inertiajs/react';
import type { ReactNode } from 'react';

import { CodeBlock, CopyField } from '@/components/code';
import { Card } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';

const contact = `{
  "data": {
    "id": 42,
    "phone": "919876543210",
    "whatsapp_user_id": "IN.13491208655302741918",
    "username": null,
    "name": "Asha Rao",
    "first_name": "Asha",
    "last_name": "Rao",
    "email": "asha@example.com",
    "status": "subscribed",
    "lists": [{ "id": 3, "name": "Customers" }],
    "tags": [{ "id": 7, "name": "vip" }],
    "attributes": { "city": "Pune" },
    "created_at": "2026-12-29T09:30:00Z",
    "updated_at": "2026-12-29T09:30:00Z"
  }
}`;

const message = `{
  "data": {
    "id": 981,
    "contact_id": 42,
    "direction": "outbound",
    "type": "template",
    "text": "Hi Asha, order 1042 has shipped.",
    "status": "queued",
    "error": null,
    "whatsapp_id": null,
    "created_at": "2026-12-29T09:30:00Z",
    "updated_at": "2026-12-29T09:30:00Z"
  }
}`;

const contents = [
    ['start', 'Getting started'],
    ['contacts', 'Contacts'],
    ['messages', 'Messages'],
    ['triggers', 'Triggered messages'],
    ['webhooks', 'Webhooks'],
    ['errors', 'Errors'],
];

function Section({ id, title, children }: { id: string; title: string; children: ReactNode }) {
    return (
        <div id={id} className="scroll-mt-6">
            <Card title={title}>
                <div className="space-y-4 text-sm leading-relaxed text-slate-700">{children}</div>
            </Card>
        </div>
    );
}

function Endpoint({ method, uri }: { method: string; uri: string }) {
    return (
        <h3 className="pt-2 font-mono text-sm font-semibold text-slate-900">
            <span className="mr-2 rounded bg-emerald-100 px-1.5 py-0.5 text-xs text-emerald-800">{method}</span>
            {uri}
        </h3>
    );
}

function Fields({ rows }: { rows: [string, string][] }) {
    return (
        <dl className="divide-y divide-slate-100 rounded-lg border border-slate-200">
            {rows.map(([name, description]) => (
                <div key={name} className="grid gap-1 px-3 py-2 sm:grid-cols-4">
                    <dt className="font-mono text-xs text-slate-900">{name}</dt>
                    <dd className="text-slate-600 sm:col-span-3">{description}</dd>
                </div>
            ))}
        </dl>
    );
}

export default function ApiDocs({ api_url }: { api_url: string }) {
    const { path } = useCompany();
    const v1 = `${api_url}/v1`;

    return (
        <AppLayout title="API guide">
            <nav aria-label="Contents" className="flex flex-wrap gap-x-4 gap-y-1 text-sm">
                {contents.map(([id, title]) => (
                    <a key={id} href={`#${id}`} className="text-emerald-700 hover:underline">
                        {title}
                    </a>
                ))}
            </nav>

            <Section id="start" title="Getting started">
                <p>
                    Create a key on the{' '}
                    <Link href={path('/integrations')} className="text-emerald-700 hover:underline">
                        Integrations
                    </Link>{' '}
                    page and send it with every request, in the <code>Authorization</code> header. A key in the URL is
                    ignored, because URLs end up in logs. Keep keys on your server, never in a web page or an app.
                </p>
                <CopyField label="Address of the API" value={v1} />
                <CodeBlock>{`curl '${v1}/contacts' \\\n  -H 'Authorization: Bearer YOUR_KEY'`}</CodeBlock>
                <p>
                    Send and expect JSON. Each key may make 120 requests a minute. Everything you read or change belongs
                    to the company the key was made for.
                </p>
            </Section>

            <Section id="contacts" title="Contacts">
                <Endpoint method="GET" uri="/v1/contacts" />
                <p>
                    Lists contacts, oldest first. All filters are optional. The contacts are in <code>data</code>, their
                    number in <code>total</code>, and <code>next_page_url</code> is null on the last page.
                </p>
                <Fields
                    rows={[
                        ['search', 'Part of a name, email address or phone number.'],
                        ['list, tag', 'The ID of a list or a tag.'],
                        ['status', 'subscribed or unsubscribed.'],
                        ['page, per_page', 'Up to 100 contacts per page. You get 25 unless you ask for more.'],
                    ]}
                />
                <CodeBlock>{`curl '${v1}/contacts?tag=7&per_page=50' \\\n  -H 'Authorization: Bearer YOUR_KEY'`}</CodeBlock>

                <Endpoint method="GET" uri="/v1/contacts/{id}" />
                <CodeBlock>{contact}</CodeBlock>
                <p>
                    People with a WhatsApp username can keep their number private. Their <code>phone</code> is null
                    until WhatsApp shares it, and <code>whatsapp_user_id</code> tells you who they are. That ID changes
                    when they change their number.
                </p>

                <Endpoint method="POST" uri="/v1/contacts" />
                <p>
                    Adds a contact, or updates the one with the same phone number. The answer has status 201 for a new
                    contact and 200 for a known one. Details you leave out stay as they are.
                </p>
                <Fields
                    rows={[
                        ['phone', 'Required. The full number with its country code.'],
                        ['name', 'The full name. Or send first_name and last_name.'],
                        ['email', 'An email address.'],
                        ['status', 'subscribed or unsubscribed.'],
                        ['lists, tags', 'Names, up to 50 each. New names are created.'],
                        [
                            'attributes',
                            'Your own fields, such as {"city": "Pune"}. Names use small letters, numbers and underscores. null removes one.',
                        ],
                        [
                            'mode',
                            'merge adds the lists, tags and attributes to what the contact has. replace leaves only the ones you send. The default is merge.',
                        ],
                    ]}
                />
                <CodeBlock>{`curl -X POST '${v1}/contacts' \\
  -H 'Authorization: Bearer YOUR_KEY' \\
  -H 'Content-Type: application/json' \\
  -d '{
    "phone": "+91 98765 43210",
    "name": "Asha Rao",
    "lists": ["Customers"],
    "tags": ["vip"],
    "attributes": { "city": "Pune" }
  }'`}</CodeBlock>

                <Endpoint method="GET" uri="/v1/lists" />
                <Endpoint method="GET" uri="/v1/tags" />
                <p>Return the ID, name and number of contacts of every list or tag.</p>
            </Section>

            <Section id="messages" title="Messages">
                <Endpoint method="POST" uri="/v1/messages" />
                <p>
                    Send <code>text</code> to someone who wrote to you in the last 24 hours, or an approved{' '}
                    <code>template</code> at any time. An unknown number becomes a contact when you send a template.
                    Unsubscribed contacts can't get templates, and templates count towards your company's sending limit.
                </p>
                <CodeBlock>{`curl -X POST '${v1}/messages' \\
  -H 'Authorization: Bearer YOUR_KEY' \\
  -H 'Content-Type: application/json' \\
  -d '{
    "to": "+919876543210",
    "template": {
      "name": "order_shipped",
      "language": "en",
      "variables": ["Asha", "1042"]
    }
  }'`}</CodeBlock>
                <p>
                    A variable can use the contact’s own details, such as <code>{'{first_name}'}</code>, or{' '}
                    <code>{'{city|your city}'}</code> with words for contacts who lack it. A template with a file in its
                    header sends the file that was saved with it. Templates whose buttons need a value can’t be sent
                    here.
                </p>
                <CodeBlock>{`{ "to": "+919876543210", "text": "Your table is ready." }`}</CodeBlock>
                <p>
                    To answer a contact without a phone number, put their <code>whatsapp_user_id</code> in{' '}
                    <code>to</code>.
                </p>
                <p>The answer has status 202, which means that the message is waiting to go out.</p>
                <CodeBlock>{message}</CodeBlock>

                <Endpoint method="GET" uri="/v1/messages/{id}" />
                <p>
                    Returns the message with its current status: queued, sent, delivered, read or failed. A failed
                    message says why in <code>error</code>. Use a webhook to hear about changes without asking. The{' '}
                    <code>type</code> is <code>text</code>, <code>template</code>, or what else was sent or received,
                    such as <code>image</code>, <code>document</code>, <code>buttons</code> or <code>location</code>.
                </p>
            </Section>

            <Section id="triggers" title="Triggered messages">
                <p>
                    Each{' '}
                    <Link href={path('/triggers')} className="text-emerald-700 hover:underline">
                        triggered message
                    </Link>{' '}
                    has its own secret URL and needs no key. This is the standard format. You can also map the fields of
                    your own format when you edit the notification.
                </p>
                <Endpoint method="POST" uri="/triggers/{secret}" />
                <CodeBlock>{`{
  "recipients": [
    {
      "phone": "+919876543210",
      "name": "Asha Rao",
      "lists": ["Customers"],
      "tags": ["order"],
      "variables": ["Asha", "1042"]
    }
  ]
}`}</CodeBlock>
                <Fields
                    rows={[
                        ['recipients', 'From 1 to 100 people. Each needs a phone. The other details are optional.'],
                        [
                            'variables',
                            "The template's values in order. Put them next to recipients instead to give everyone the same ones.",
                        ],
                    ]}
                />
                <p>
                    Every person is added to your contacts or updated. Unsubscribed people, repeated numbers and people
                    without a value for a variable are skipped, and the answer says so. Status 202 means that at least
                    one message is waiting to go out, and 200 that everyone was skipped.
                </p>
                <CodeBlock>{`{
  "data": {
    "request_id": 310,
    "status": "queued",
    "queued": 1,
    "skipped": 0,
    "recipients": [{ "phone": "919876543210", "skipped": null }]
  }
}`}</CodeBlock>
                <p>
                    To repeat a call safely, send an <code>Idempotency-Key</code> header with a value of your own, such
                    as the order number. A second call with the same key within 30 days sends nothing and returns the
                    first answer, with the header <code>Idempotent-Replayed: true</code>. A refused call doesn't use up
                    its key. A notification takes 120 calls a minute, of at most 256 KB each.
                </p>
            </Section>

            <Section id="webhooks" title="Webhooks">
                <p>
                    Add an address on the{' '}
                    <Link href={path('/webhooks')} className="text-emerald-700 hover:underline">
                        Webhooks
                    </Link>{' '}
                    page, and we post these events to it as JSON.
                </p>
                <Fields
                    rows={[
                        ['message.received', 'A contact wrote to you. data has message and contact.'],
                        [
                            'message.status',
                            'A message you sent was sent, delivered, read or failed. data has message and contact.',
                        ],
                        ['contact.created', 'A contact was added. data has contact.'],
                        ['contact.updated', 'A contact was changed. data has contact.'],
                    ]}
                />
                <CodeBlock>{`{
  "id": "0198c1f2-7c1e-7c55-9d0a-5b3d1f0a9e11",
  "event": "message.received",
  "created_at": "2026-12-29T09:30:00Z",
  "data": {
    "message": { "id": 982, "direction": "inbound", "text": "Is it in stock?", … },
    "contact": { "id": 42, "phone": "919876543210", "name": "Asha Rao", … }
  }
}`}</CodeBlock>
                <p>Importing a file of contacts doesn't send contact events.</p>
                <Fields
                    rows={[
                        [
                            'X-Webhook-Id',
                            'The same as id. It stays the same on every retry, so use it to skip repeats.',
                        ],
                        ['X-Webhook-Event', 'The name of the event.'],
                        ['X-Webhook-Timestamp', 'When this attempt was made, in seconds since 1970.'],
                        ['X-Webhook-Signature', 'Present when the webhook has a secret.'],
                    ]}
                />
                <p>
                    To check the signature, join the timestamp, a dot and the raw body, and compute their HMAC-SHA256
                    with your secret. Refuse requests with an old timestamp.
                </p>
                <CodeBlock>{`const expected = 'sha256=' + crypto
  .createHmac('sha256', secret)
  .update(request.headers['x-webhook-timestamp'] + '.' + rawBody)
  .digest('hex');
const received = request.headers['x-webhook-signature'] ?? '';

const valid = received.length === expected.length
  && crypto.timingSafeEqual(Buffer.from(received), Buffer.from(expected));`}</CodeBlock>
                <p>
                    Answer with any 2xx status within 10 seconds. If your address can't be reached or answers 408, 429
                    or 5xx, we try again after 1, 5 and 15 minutes. Redirects aren't followed. You can send a failed
                    event again from the delivery log, which keeps 30 days.
                </p>
            </Section>

            <Section id="errors" title="Errors">
                <Fields
                    rows={[
                        ['401', 'The key is missing, wrong or revoked.'],
                        ['403', 'The company is suspended.'],
                        ['404', 'There is no such record in your company, or the secret URL was replaced.'],
                        ['409', "WhatsApp isn't connected, or the notification is switched off."],
                        ['422', 'Something in the request is wrong. For the API, errors names each field.'],
                        ['429', 'Too many requests, or your company reached its sending limit.'],
                    ]}
                />
                <CodeBlock>{`{
  "message": "This contact is unsubscribed.",
  "errors": { "to": ["This contact is unsubscribed."] }
}`}</CodeBlock>
            </Section>
        </AppLayout>
    );
}
