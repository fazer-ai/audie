<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/logo-dark.png">
  <img alt="fazer.ai" src="docs/readme/logo-light.png" width="200">
</picture>

# fazer.ai audie

**Ouça e dite textos em qualquer app no seu computador.**

**Português (Brasil)** · [English](README-en.md)

![License: MIT](https://img.shields.io/badge/license-MIT-3B82F6)
![macOS, Windows, Ubuntu](https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Ubuntu-555)

</div>

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/abertura-pt-dark.png">
  <img alt="Uma mensagem com a palavra lida em destaque, a barra do audie com pausar e parar e os atalhos de ler e ditar." src="docs/readme/abertura-pt-light.png" width="100%">
</picture>
</p>

O audie lê em voz alta o texto selecionado em qualquer app e marca cada palavra enquanto a pronuncia. Você dita e o texto aparece onde está o cursor. A leitura e o ditado rodam no seu computador sem conta e funcionam offline após o download das vozes e dos modelos.

## O que faz

### Ler em voz alta

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/leitura-pt-dark.png">
  <img alt="Tela Leitura, com o atalho, a velocidade de 0,5x a 4,5x em palavras por minuto e a voz de cada idioma." src="docs/readme/leitura-pt-light.png" width="100%">
</picture>
</p>

- **Marcação.** Acompanhe cada palavra no próprio texto com marca-texto ou sublinhado em seis cores. Se o app ou o sistema impedir, o texto aparece na barra com a palavra em destaque.
- **Velocidade.** Ajuste de 0,5x a 4,5x sem mudar o tom da voz. Veja também a velocidade em palavras por minuto (1x ≈ 200 WPM).
- **Vozes.** A escolha automática usa a voz mais natural disponível no idioma do texto. Você pode fixar uma por idioma.
- **Preparo do texto.** O audie consulta sua lista de pronúncia e, em português do Brasil, fala números, datas e símbolos por extenso. Se você usar IA para preparar abreviações, tabelas, código e links, o audie passa a marcar uma frase por vez.

### Ditar

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/ditado-pt-dark.png">
  <img alt="Tela Ditado, com o atalho, o microfone e o modelo de fala baixado no computador." src="docs/readme/ditado-pt-light.png" width="100%">
</picture>
</p>

- **Atalho.** Segure o atalho enquanto fala ou toque uma vez para começar e outra para terminar.
- **Depois do ditado.** O audie usa sua lista de nomes e termos e remove hesitações e repetições em três níveis. Você também pode configurar o audie para apertar Enter e enviar.
- **Ajustes com IA.** Ative a IA para todo ditado ou só com um segundo atalho. Se a IA falhar, o audie digita o que você disse.
- **Prompts.** Crie os seus ou use os prontos para limpar o texto, escrever uma mensagem profissional, organizar em tópicos ou traduzir para o inglês.

### No dia a dia

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/historico-pt-dark.png">
  <img alt="Tela Histórico, com leituras e ditados e uma leitura tocando com a palavra marcada." src="docs/readme/historico-pt-light.png" width="100%">
</picture>
</p>

- **Barra.** Uma pequena barra aparece sobre os outros apps enquanto o audie lê ou escuta. Você pode deixá-la em cima, embaixo ou escondida.
- **Histórico.** Pesquise leituras e ditados, ouça de novo com a palavra marcada, marque favoritos, copie textos ou apague registros. Por padrão, o histórico dura um mês e os favoritos ficam.
- **Áudio e vídeo em texto.** Solte um arquivo na janela ou escolha pelo botão do Histórico. O audie transcreve no seu computador e guarda o texto no histórico.
- **Primeiro uso.** Siga o passo a passo para baixar o necessário, conceder permissões e testar a leitura e o ditado.

## Atalhos

| Ação | macOS | Windows e Ubuntu |
| --- | --- | --- |
| Ler a seleção ou parar a leitura | Option+Shift+S | Ctrl+Shift+S |
| Ditar | Option+Space | Ctrl+Space |
| Pausar ou retomar a leitura | Sem atalho padrão | Sem atalho padrão |
| Ditar e ajustar com IA | Sem atalho padrão | Sem atalho padrão |

Você pode trocar todos os atalhos.

## Privacidade

O audie grava, transcreve e lê no seu computador. O áudio do ditado nunca sai dele, e você pode guardar só o texto no histórico. Você pode desligar o histórico local separadamente para leituras e ditados. Se o sistema reconhecer um campo de senha, o audie não mexe nele.

A IA vem desligada. Ao usá-la, você envia o texto daquela leitura ou daquele ditado ao serviço escolhido, com sua conta e sua chave. Você pode usar OpenAI, Anthropic, OpenRouter, Groq ou outro serviço compatível com a API da OpenAI. Com Ollama ou LM Studio no seu computador, o texto fica nele. O audie guarda sua chave no chaveiro do sistema.

Fora isso, o audie só usa a internet para baixar os modelos que você escolhe e procurar uma nova versão uma vez por dia. Você pode desligar essa verificação. Se você enviar um feedback, a mensagem vai para a fazer.ai com a versão do audie, o sistema e os códigos dos últimos erros. O audie não exige conta.

## Vozes e modelos

| Modelo | Uso | Idiomas | Download |
| --- | --- | --- | --- |
| Parakeet Ultra | Ditado | 25 idiomas | 740 MB |
| Canora Portuguese | Leitura | Português do Brasil | 355 MB |
| Kokoro-82M | Leitura | 9 idiomas | 192 MB |

No macOS, as vozes do sistema também leem sem baixar nada.

## Onde roda

- **macOS 13.4 ou mais novo, com Apple silicon ou Intel.** O audie pede permissão de Acessibilidade para ler a seleção e digitar. Para ditar, permita o acesso ao microfone.
- **Windows 10 e 11, 64 bits.** O ditado usa a placa de vídeo via Vulkan quando possível. Caso contrário, usa o processador.
- **Ubuntu 24.04 ou mais novo com GNOME.** No 24.04, os atalhos ficam nas Configurações do GNOME e você toca uma vez para começar o ditado e outra para terminar. No 26.04, a barra e a marcação de palavras ficam desligadas até o XWayland 24.1.11. Versões anteriores da série 24.1 podem encerrar sua sessão quando uma dessas janelas abre.

## Compilar

```sh
bun install
bun dev         # Executa o app
bun run bundle  # Gera um pacote sem assinar
```

Use a versão do Rust fixada em [desktop/rust-toolchain.toml](desktop/rust-toolchain.toml), Bun 1.4 e CMake. No Ubuntu, instale também os pacotes de [desktop/packaging/linux/packages.txt](desktop/packaging/linux/packages.txt).

O audie usa Rust e Tauri, React para as configurações e janelas nativas para a barra e a marcação de palavras. A interface oferece português do Brasil e inglês. Veja a [arquitetura do app](docs/architecture.md).

## Créditos e licença

O ditado partiu do [Handy](https://github.com/cjpais/Handy), de CJ Pais. A leitura partiu do [Parrot](https://github.com/rishiskhare/parrot), de Rishi Khare. Consulte os [créditos](NOTICE) e a [origem dos arquivos](docs/provenance.md).

A FAZER.AI LTDA distribui o audie sob a [licença MIT](LICENSE). Cada modelo tem sua própria licença, que o app mostra antes do download.
