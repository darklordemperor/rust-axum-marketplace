use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor, message::header::ContentType,
};

#[derive(Clone)]
pub struct Mailer {
    host: String,
    port: u16,
    from: String,
}

impl Mailer {
    pub fn new(host: String, port: u16, from: String) -> Self {
        Self { host, port, from }
    }

    pub async fn send_plain(&self, to: &str, subject: &str, body: &str) {
        let Ok(from_mb) = self.from.parse() else {
            return;
        };
        let Ok(to_mb) = to.parse() else {
            return;
        };

        let Ok(email) = Message::builder()
            .from(from_mb)
            .to(to_mb)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body.to_string())
        else {
            return;
        };

        let transport = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&self.host)
            .port(self.port)
            .build();

        if let Err(err) = transport.send(email).await {
            tracing::warn!(error = %err, to, subject, "mailpit smtp send skipped");
        }
    }
}
