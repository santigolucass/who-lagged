# Who Lagged?

**Descubra o que fez seu jogo travar.** O Who Lagged? fica na bandeja do Windows, percebe quando você
abre um jogo e grava o tempo de cada quadro junto com o que o PC estava fazendo. Quando você fecha o
jogo, ele abre um relatório que diz, em palavras simples, a causa mais provável das travadas, quedas
de FPS ou crashes, e o que tentar.

[Read in English](README.md)

> **Causa provável: Outro app disputando com o jogo** (confiança alta).
> python.exe usou cerca de 31% da sua placa de vídeo enquanto você jogava.

De um relatório real: uma ferramenta de IA estava gerando em segundo plano enquanto o Overwatch travava.

## O que ele detecta

- **Travadas** (quadros longos isolados) e **quedas de FPS** (segundos de FPS baixo), cada uma com a
  causa provável e as evidências: temperatura e limite de energia da GPU, queda de clock, memória de
  vídeo, RAM, disco, núcleos da CPU e quais outros apps usavam CPU, disco, GPU ou memória de vídeo.
- **Crashes**: do jogo, reinício do driver de vídeo, erros de hardware e reinícios do PC, lidos do
  log de eventos do Windows.
- **Apps em segundo plano** que roubam a GPU ou a memória dela, como geradores de imagem e vídeo com IA.

Cada relatório tem um veredito simples no topo, detalhes avançados embaixo e um botão **Copiar para
IA**, que copia o diagnóstico com um prompt pronto para colar no ChatGPT, Claude ou outro assistente.

## Leve de propósito

- Cerca de 0,03–0,04% de CPU e 60 MB de RAM em sessões reais. Todo relatório mostra quanto ele usou.
- O tempo dos quadros vem do próprio rastreamento de eventos do Windows, pelo
  [PresentMon](https://github.com/GameTechDev/PresentMon) da Intel. Ele nunca mexe no processo do
  jogo, então é seguro com anti-cheat (testado no Overwatch).
- Nada é enviado. Os relatórios ficam no seu PC.

## Instalar

1. Baixe `WhoLagged-<versão>-win64.zip` na
   [última versão](https://github.com/santigolucass/who-lagged/releases/latest) (em **Assets**).
2. Descompacte em `C:\Program Files\WhoLagged`. O app roda como administrador a cada login (o Windows
   só deixa programas de administrador lerem o tempo dos quadros), então deixe ele numa pasta que só
   administradores podem alterar.
3. Abra o `who-lagged.exe` e clique em **Sim** no aviso de administrador. O aviso aparece só desta vez:
   depois, o Who Lagged? abre sozinho com o Windows.
4. Até a assinatura digital ser aprovada, o Windows pode dizer **"O Windows protegeu o computador"**.
   Clique em **Mais informações** e depois em **Executar assim mesmo**.

Depois é só jogar. O ícone fica cinza esperando, verde gravando e amarelo em pausa. Clique com o botão
direito para pausar, escolher o jogo entre os apps abertos, abrir o último relatório ou o histórico,
ou trocar o idioma.

Relatórios e gravações ficam em `%LOCALAPPDATA%\WhoLagged`. As últimas 50 sessões são guardadas, até 1 GB.

**Desinstalar:** clique com o botão direito no ícone, desmarque **Iniciar com o Windows**, escolha
**Sair** e apague a pasta do app e `%LOCALAPPDATA%\WhoLagged`.

## Limitações conhecidas

- **Só placas de vídeo NVIDIA.** Placas AMD e Intel ainda não são suportadas: o app grava o tempo dos
  quadros, CPU, RAM e disco, mas não tem os sensores da GPU. Veja
  [a issue de suporte a AMD](https://github.com/santigolucass/who-lagged/issues/1).
- **Só Windows 10 (22H2) e 11, 64 bits.**
- **Ainda sem assinatura digital.** O SmartScreen avisa na primeira vez até a assinatura ser aprovada.
- Se o jogo ficar 5 segundos ou mais sem mostrar quadros, esse tempo conta como alt-tab ou minimizado,
  não como congelamento.
- Testado até agora em um PC (Ryzen 7 9800X3D, RTX 5070 Ti). Relatos de outros hardwares são bem-vindos.

## Política de assinatura de código

Assinatura de código gratuita fornecida por [SignPath.io](https://about.signpath.io), certificado da
[SignPath Foundation](https://signpath.org) (pedido em andamento). Só as versões geradas pelo
[workflow de Release](.github/workflows/release.yml) a partir de uma tag deste repositório são
assinadas. Responsável e aprovador: [@santigolucass](https://github.com/santigolucass).

**Privacidade:** este programa não envia nenhuma informação para outros sistemas na rede. Tudo o que
ele grava fica em `%LOCALAPPDATA%\WhoLagged` no seu PC, a menos que você decida compartilhar.

## Licença

MIT. Inclui o Intel PresentMon (MIT) e as bibliotecas Rust listadas em
[THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
