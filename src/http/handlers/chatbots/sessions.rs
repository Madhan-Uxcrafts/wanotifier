use laravel::inertia::{self, Page, props};

use crate::models::{Chatbot, ChatbotSession, ChatbotVersion, ChatbotVisit, Company, Conversation, Flow, Message};

/// One contact's way through a chatbot.
pub async fn show(_company: Company, chatbot: Chatbot, mut chatbot_session: ChatbotSession) -> laravel::Result<Page> {
    chatbot_session.load(ChatbotSession::contact).await?;
    let visits = chatbot_session
        .chatbot_visits()
        .order_by(ChatbotVisit::id)
        .limit(1000)
        .get()
        .await?;
    let messages = Message::query()
        .filter(Message::chatbot_session_id.eq(chatbot_session.id))
        .order_by(Message::id)
        .limit(1000)
        .get()
        .await?;
    let version = ChatbotVersion::find_or_fail(chatbot_session.chatbot_version_id).await?;
    let flow: Flow = (*version.flow).clone();
    let conversation = Conversation::first_where(Conversation::contact_id.eq(chatbot_session.contact_id)).await?;

    Ok(inertia::render(
        "Chatbots/Session",
        props! {
            chatbot, session => chatbot_session, visits, messages, flow, version_number => version.number,
            conversation_id => conversation.map(|conversation| conversation.id),
        },
    ))
}
