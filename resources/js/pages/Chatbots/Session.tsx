import { Card, EmptyState, LinkButton } from '@/components/ui';
import { useCompany } from '@/hooks/useCompany';
import AppLayout from '@/layouts/AppLayout';
import { type Message, formatDate } from '@/types';
import {
    type Chatbot,
    type ChatbotSession,
    type Flow,
    type Visit,
    outputLabel,
    sessionLabels,
    stepName,
} from '@/types/chatbots';

interface Props {
    chatbot: Chatbot;
    session: ChatbotSession;
    visits: Visit[];
    messages: Message[];
    flow: Flow;
    version_number: number;
    conversation_id: number | null;
}

export default function Session({ chatbot, session, visits, messages, flow, version_number, conversation_id }: Props) {
    const { path } = useCompany();

    return (
        <AppLayout
            title={`${session.contact.name} and ${chatbot.name}`}
            actions={
                <>
                    <LinkButton variant="secondary" href={path(`/chatbots/${chatbot.id}`)}>
                        Results
                    </LinkButton>
                    {conversation_id && (
                        <LinkButton href={path(`/conversations/${conversation_id}`)}>Open in inbox</LinkButton>
                    )}
                </>
            }
        >
            <p className="text-sm text-slate-600">
                {sessionLabels[session.status]} · started {formatDate(session.created_at)}
                {session.ended_at && ` · ended ${formatDate(session.ended_at)}`} · version {version_number}
            </p>
            {session.error && <p className="rounded-lg bg-rose-50 p-3 text-sm text-rose-800">{session.error}</p>}

            <div className="grid gap-6 lg:grid-cols-2">
                <Card title="Path through the steps">
                    <ol className="space-y-3 text-sm">
                        {visits.map((visit) => {
                            const step = flow.steps.find((item) => item.key === visit.step);

                            return (
                                <li key={visit.id} className="border-l-2 border-slate-200 pl-3">
                                    <p className="font-medium">{stepName(flow, visit.step)}</p>
                                    <p className="text-xs text-slate-500">
                                        {formatDate(visit.created_at)}
                                        {visit.outcome && ` · ${outputLabel(step, visit.outcome)}`}
                                    </p>
                                    {visit.detail && <p className="break-words text-slate-600">{visit.detail}</p>}
                                    {visit.error && <p className="text-rose-600">{visit.error}</p>}
                                </li>
                            );
                        })}
                    </ol>
                </Card>
                <Card title="Messages from the chatbot">
                    {messages.length === 0 ? (
                        <EmptyState title="It sent nothing" />
                    ) : (
                        <ul className="space-y-3 text-sm">
                            {messages.map((message) => (
                                <li key={message.id}>
                                    <p className="whitespace-pre-wrap">{message.body}</p>
                                    <p className="text-xs text-slate-500">
                                        {formatDate(message.created_at)} · {message.status}
                                    </p>
                                    {message.error && <p className="text-xs text-rose-600">{message.error}</p>}
                                </li>
                            ))}
                        </ul>
                    )}
                </Card>
            </div>
        </AppLayout>
    );
}
