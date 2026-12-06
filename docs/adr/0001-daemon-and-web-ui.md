# ADR 0001: Daemon headless + UI web

Status: aceito

## Contexto
O app precisa manter agentes rodando mesmo com a janela fechada, rodar em Mac/Linux/Windows e, no futuro, permitir acesso remoto.

## Decisão
Um daemon headless concentra toda a lógica. A UI é uma aplicação web que fala com ele por REST e WebSocket. O desktop é um shell fino que hospeda essa UI.

## Consequências
- (+) Agentes sobrevivem ao fechamento da UI. Acesso remoto vem de graça.
- (+) UI testável no navegador, sem o shell.
- (−) É preciso proteger a API local (token, Origin, loopback).
- (−) Ciclo de vida do daemon (instalar, atualizar, reiniciar) vira responsabilidade nossa.
