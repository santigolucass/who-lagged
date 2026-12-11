# Who Lagged?

O Who Lagged? descobre o que fez seu jogo travar. Ele fica perto do relógio, percebe quando você
abre um jogo e grava o tempo de cada quadro junto com o que o PC estava fazendo. Quando você fecha o
jogo, ele abre um relatório que diz, em palavras simples, a causa mais provável das travadas, quedas
de FPS ou crashes. Por exemplo: "GPU superaquecendo", "RAM cheia, Windows usando o disco",
"Chrome usando 40% da CPU".

[Read in English](README.md)

- **Leve.** Usa bem menos de 1% da CPU e cerca de 20 MB de RAM. Todo relatório mostra exatamente quanto ele usou.
- **Seguro com anti-cheat.** Ele nunca mexe no processo do jogo. O tempo dos quadros vem do próprio
  rastreamento de eventos do Windows, pelo PresentMon da Intel.
- **Privado.** Nada é enviado. Os relatórios ficam no seu PC.
- Por enquanto, só placas de vídeo NVIDIA. Windows 10 (22H2) e 11, 64 bits.

## Instalar

1. Baixe `WhoLagged-<versão>-win64.zip` em Releases e descompacte em
   `C:\Program Files\WhoLagged` (o Windows pede permissão de administrador para copiar). O app roda
   como administrador a cada login, então deixe ele numa pasta que só administradores podem alterar.
2. Abra o `who-lagged.exe` e clique em **Sim** no aviso de administrador do Windows. O Windows só
   deixa programas de administrador lerem o tempo dos quadros. O aviso aparece só desta vez: depois,
   o Who Lagged abre sozinho com o Windows.
3. **"O Windows protegeu o computador"?** O app ainda não tem assinatura digital. Clique em
   **Mais informações** e depois em **Executar assim mesmo**.

Depois é só jogar. O ícone fica cinza esperando, verde gravando e amarelo em pausa. Clique com o
botão direito nele para pausar, abrir o último relatório, ver o histórico ou trocar o idioma.

## Onde ficam os arquivos

Relatórios e gravações ficam em `%LOCALAPPDATA%\WhoLagged`. As últimas 50 sessões são guardadas, até 1 GB.

## Desinstalar

Clique com o botão direito no ícone, desmarque **Iniciar com o Windows** e escolha **Sair**. Depois
apague a pasta do app e `%LOCALAPPDATA%\WhoLagged`.

Licença: MIT. Inclui o Intel PresentMon (MIT). Veja `THIRD_PARTY_LICENSES.md`.
