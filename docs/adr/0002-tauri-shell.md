# ADR 0002: Tauri como shell desktop

Status: aceito

## Contexto
Precisamos de um shell multiplataforma leve que hospede a UI web e sobe o daemon.

## Decisão
Tauri (Rust + WebView do sistema).

## Consequências
- (+) Binários pequenos, bom encaixe com um daemon em Rust.
- (−) As WebViews variam por SO (WebKit, WebView2, WebKitGTK). Testar a UI nas três.
- (−) Menos ecossistema pronto que o Electron. Aceitável, porque o shell quase não tem lógica.
