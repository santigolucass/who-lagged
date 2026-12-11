use super::{gb, CulpritText, Key};
use crate::analysis::rules::{Culprit, Evidence};
use crate::analysis::verdict::Finding;

pub fn key(k: Key) -> &'static str {
    use Key::*;
    match k {
        VerdictLikely => "Causa provável",
        ConfHigh => "confiança alta",
        ConfMedium => "confiança média",
        ConfLow => "confiança baixa",
        NoProblems => "Nenhum problema encontrado",
        NoProblemsDetail => "O jogo rodou liso: nenhuma travada ou queda de FPS foi detectada.",
        NotEnoughData => "Dados insuficientes: a sessão foi curta demais ou nenhum quadro foi gravado.",
        GpuDataUnavailable => "Dados da GPU indisponíveis (nenhuma placa NVIDIA compatível foi encontrada).",
        AvgFps => "FPS médio",
        Low1Fps => "FPS 1% low",
        Duration => "Duração",
        Stutters => "Travadas",
        LowFpsPeriods => "Quedas de FPS",
        Crashes => "Crashes",
        WhatYouCanTry => "O que você pode tentar",
        WhyItMatters => "Por que isso causa lag",
        OtherFindings => "Outras coisas que notamos",
        AdvancedDetails => "Detalhes avançados",
        EventTable => "Todos os problemas encontrados",
        ColTime => "Tempo",
        ColKind => "Tipo",
        ColWorstFrame => "Pior quadro",
        ColCulprit => "Causa provável",
        ColEvidence => "Evidências",
        SystemSpecs => "Seu PC",
        SelfUsage => "Uso do próprio Who Lagged?",
        CopyForAi => "Copiar para IA",
        Copied => "Copiado! Cole no ChatGPT, Claude ou outro assistente de IA.",
        PausedRange => "pausado",
        History => "Who Lagged? — histórico de sessões",
        ReportTruncated => "A gravação terminou de repente (o jogo ou o PC pode ter travado). O relatório usa tudo o que foi salvo.",
        AiPromptIntro => "Você é um especialista em desempenho de PCs para jogos. Abaixo está um diagnóstico do Who Lagged?, uma ferramenta que gravou o hardware do meu PC enquanto eu jogava e detectou travadas, quedas de FPS e crashes. Explique de forma simples o que provavelmente causou os problemas e depois me dê soluções passo a passo, da mais fácil para a mais difícil. Se algo não estiver claro, faça perguntas antes de supor. Responda em português do Brasil.",
        FpsTimeline => "FPS durante a sessão",
        KindStutter => "Travada",
        KindLowFps => "Queda de FPS",
        KindCrash => "Crash",
        ChartGpuTemp => "Temperatura da GPU (°C)",
        ChartGpuClock => "Clock da GPU (MHz)",
        ChartGpuUtil => "Uso da GPU (%)",
        ChartVram => "Memória de vídeo em uso (MB)",
        ChartCpu => "Núcleo mais ocupado da CPU (%)",
        ChartRam => "RAM livre (MB)",
        ChartDisk => "Disco do jogo ocupado (%)",
        SpecCpu => "Processador",
        SpecRam => "RAM",
        SpecGpu => "Placa de vídeo",
        SpecDriver => "Driver NVIDIA",
        SpecWindows => "Build do Windows",
        SpecDisplay => "Monitor",
        SpecPowerPlan => "Plano de energia",
        SpecGameDrive => "Disco do jogo",
        DriveSsd => "SSD",
        DriveHdd => "HD (disco rígido)",
        DriveUnknown => "Desconhecido",
        HistoryEmpty => "Nenhuma sessão gravada ainda. Jogue algo e o relatório aparece aqui.",
        ColGame => "Jogo",
        ColDate => "Data",
        ColResult => "Resultado",
        Confidence => "Confiança",
        Legend => "Marcas vermelhas: travadas. Laranja: quedas de FPS. Preto: crashes. Cinza: pausado.",
        CrashGame => "O jogo travou e fechou",
        CrashDriver => "O driver de vídeo travou",
        CrashPc => "Seu PC travou ou reiniciou",
        CrashHardware => "O Windows registrou um erro de hardware",
        CrashCauseLabel => "Causa provável do crash",
        CrashNoCause => "Não vimos nenhum problema de hardware no momento do crash, então o mais provável é que a causa seja o próprio jogo ou os arquivos dele. Atualize o jogo e o driver da NVIDIA, verifique os arquivos do jogo no launcher e use Copiar para IA para investigar mais.",
        PerformanceHeading => "Travadas e quedas de FPS",
        ShortSession => "Curta demais para analisar",
        TrayIdle => "Who Lagged? está esperando um jogo",
        TrayPause => "Pausar gravação",
        TrayResume => "Continuar gravação",
        TrayOpenLast => "Abrir último relatório",
        TrayHistory => "Histórico de relatórios",
        TrayStartWithWindows => "Iniciar com o Windows",
        TrayOpenReportOnExit => "Abrir o relatório quando o jogo fechar",
        TrayLanguage => "Idioma",
        TrayLangAuto => "Igual ao Windows",
        TrayNeverTrack => "Não acompanhar este jogo",
        TrayRecordApp => "Gravar um app aberto",
        TrayNoApps => "Nenhum app aberto",
        TrayOpenFolder => "Abrir pasta de dados",
        TrayAbout => "Sobre o Who Lagged?",
        TrayQuit => "Sair",
        AlreadyRunning => "O Who Lagged? já está aberto. Procure o ícone perto do relógio.",
        AutostartFailed => "O Windows não aceitou a mudança em \"Iniciar com o Windows\", então nada foi alterado.",
        NoReportYet => "Ainda não há relatórios. Jogue e o relatório abre quando você fechar o jogo.",
        AboutText => "O Who Lagged? descobre o que fez seu jogo travar.\nGratuito e de código aberto (MIT). Nada é enviado: os relatórios ficam neste PC.",
    }
}

pub fn culprit(c: Culprit) -> CulpritText {
    use Culprit::*;
    match c {
        GpuThermal => CulpritText {
            title: "Placa de vídeo superaquecendo",
            what: "Sua placa de vídeo esquentou demais e reduziu a velocidade para esfriar.",
            why: "Quando a GPU reduz o clock, ela de repente gera menos quadros, e você sente isso como travadas e quedas de FPS.",
            advice: &[
                "Limpe a poeira das ventoinhas e do dissipador da placa de vídeo.",
                "Melhore o fluxo de ar do gabinete: as ventoinhas devem puxar ar para dentro e para fora, sem nada bloqueando.",
                "Limite o FPS ou baixe os gráficos para a placa trabalhar menos.",
            ],
        },
        GpuPowerLimit => CulpritText {
            title: "Placa de vídeo no limite de energia",
            what: "Sua placa de vídeo usou toda a energia permitida e precisou desacelerar.",
            why: "No limite de energia a GPU baixa o clock, e o tempo entre quadros dá saltos.",
            advice: &[
                "Limite o FPS (no jogo ou no app da NVIDIA) para a placa precisar de menos energia.",
                "Baixe configurações pesadas como ray tracing ou resolução.",
                "Confira se os cabos de energia da placa estão bem encaixados.",
            ],
        },
        GpuMaxed => CulpritText {
            title: "Placa de vídeo no máximo",
            what: "Sua placa de vídeo estava com carga total e não conseguia gerar mais quadros.",
            why: "O jogo pede mais do que a GPU consegue desenhar nessas configurações, então o FPS cai nas cenas pesadas.",
            advice: &[
                "Baixe os gráficos ou a resolução, começando por sombras e ray tracing.",
                "Ative o DLSS ou outro upscaler se o jogo tiver.",
                "Atualize o driver da NVIDIA.",
            ],
        },
        VramFull => CulpritText {
            title: "Memória de vídeo cheia",
            what: "A memória da sua placa de vídeo (VRAM) estava cheia.",
            why: "Quando a VRAM acaba, o jogo precisa trocar texturas pela memória do sistema, que é mais lenta, e isso causa engasgos.",
            advice: &[
                "Baixe a qualidade das texturas — é o que mais usa memória de vídeo.",
                "Baixe a resolução ou ative o DLSS.",
                "Feche outros apps que usam a GPU, como navegador com vídeo ou programas de gravação.",
            ],
        },
        RamFull => CulpritText {
            title: "RAM cheia, Windows usando o disco como memória",
            what: "Seu PC ficou sem RAM livre, então o Windows começou a jogar memória para o disco.",
            why: "Ler memória de volta do disco é milhares de vezes mais lento que a RAM, então o jogo congela por instantes.",
            advice: &[
                "Feche navegadores, overlays do Discord e outros apps pesados antes de jogar.",
                "Baixe a qualidade das texturas no jogo.",
                "Se isso se repetir, a solução de verdade é colocar mais RAM.",
            ],
        },
        DiskBottleneck => CulpritText {
            title: "Disco lento ou ocupado demais",
            what: "O disco onde o jogo está ficou totalmente ocupado na hora em que o jogo precisava carregar algo.",
            why: "Os jogos carregam texturas e mapas enquanto você joga; quando o disco não acompanha, o jogo espera.",
            advice: &[
                "Mova o jogo para um SSD se ele estiver em um HD.",
                "Pause downloads, atualizações de jogos e verificações do antivírus enquanto joga.",
                "Deixe pelo menos 15% do disco livre.",
            ],
        },
        CpuBottleneck => CulpritText {
            title: "Processador (CPU) sobrecarregado",
            what: "Seu processador estava no limite enquanto a placa de vídeo esperava por ele.",
            why: "A CPU prepara cada quadro; quando ela está no máximo, a GPU fica parada e os quadros chegam atrasados.",
            advice: &[
                "Feche apps em segundo plano, principalmente navegadores e launchers.",
                "Baixe configurações que pesam na CPU: distância de visão, multidões, física.",
                "Limite o FPS um pouco abaixo do que você costuma ter, para deixar os quadros mais estáveis.",
            ],
        },
        CpuThrottling => CulpritText {
            title: "Processador desacelerando",
            what: "Seu processador reduziu a velocidade enquanto estava sob carga.",
            why: "Isso geralmente indica calor ou limite de energia; uma CPU mais lenta entrega quadros atrasados.",
            advice: &[
                "Coloque o plano de energia do Windows em Equilibrado ou Alto desempenho (e ligue o notebook na tomada).",
                "Verifique o resfriamento da CPU: limpe a poeira e confira se a ventoinha do cooler funciona.",
                "Em notebooks, use o modo de desempenho do fabricante.",
            ],
        },
        BackgroundApp => CulpritText {
            title: "Outro app disputando com o jogo",
            what: "Outro programa de repente usou muita CPU ou disco enquanto você jogava.",
            why: "Cada pedaço de CPU ou disco que ele usa é tempo que o jogo precisa esperar.",
            advice: &[
                "Feche o app indicado abaixo enquanto joga.",
                "Veja se ele estava fazendo alguma atualização ou verificação e agende isso para depois.",
            ],
        },
        OnIntegratedGpu => CulpritText {
            title: "Jogo rodando no vídeo integrado, que é fraco",
            what: "O jogo não estava usando sua placa NVIDIA; ele rodou no vídeo integrado do processador.",
            why: "O vídeo integrado é muito mais lento que uma placa dedicada, então o FPS vai ser baixo de qualquer jeito.",
            advice: &[
                "Abra Configurações do Windows › Sistema › Tela › Gráficos, escolha o jogo e selecione \"Alto desempenho\".",
                "Ou no Painel de Controle da NVIDIA › Gerenciar as configurações 3D › Configurações do programa, escolha o processador NVIDIA para o jogo.",
                "Em notebooks, ligue o carregador antes de jogar.",
            ],
        },
        DriverOrHardware => CulpritText {
            title: "Driver de vídeo travou ou erro de hardware",
            what: "O driver da NVIDIA travou ou o Windows registrou um erro de hardware.",
            why: "Quando o driver reinicia, o jogo congela ou fecha.",
            advice: &[
                "Instale o driver NVIDIA mais recente (instalação limpa).",
                "Remova qualquer overclock de GPU ou memória e teste de novo.",
                "Se continuar acontecendo, verifique temperaturas e a fonte de alimentação.",
            ],
        },
        Unknown => CulpritText {
            title: "Nenhuma causa clara no hardware",
            what: "Não encontramos um problema de hardware que coincida com essas travadas.",
            why: "Motivos comuns são o jogo compilando shaders, carregando novas áreas ou o próprio jogo — não o seu PC.",
            advice: &[
                "Procure atualizações do jogo e problemas de desempenho conhecidos dele.",
                "Deixe o jogo terminar de compilar os shaders na primeira vez antes de avaliar o desempenho.",
                "Use Copiar para IA para investigar mais a fundo com um assistente.",
            ],
        },
    }
}

pub fn evidence(e: &Evidence) -> String {
    use Evidence::*;
    match e {
        GpuTemp { c } => format!("A GPU chegou a {c} °C"),
        ThermalThrottleFlag => "A GPU reduziu a velocidade por causa do calor".into(),
        ClockDrop { from_mhz, to_mhz } => format!("O clock da GPU caiu de {from_mhz} para {to_mhz} MHz"),
        PowerAtLimit { w, limit_w } => format!("A GPU consumiu {w:.0} W de um limite de {limit_w:.0} W"),
        PowerCapFlag => "A GPU atingiu o limite de energia".into(),
        GpuUtil { pct } => format!("Uso da GPU {pct}%"),
        VramUsed { used_mb, total_mb } => {
            format!("Memória de vídeo: {:.1} de {:.1} GB em uso", gb(*used_mb), gb(*total_mb))
        }
        VramHolder { name, mb } => format!("{name} estava ocupando {:.1} GB de memória de vídeo", gb(*mb)),
        RamAvail { mb, pct } => format!("Apenas {mb} MB de RAM livre ({pct:.0}%)"),
        CommitNearLimit { used_mb, limit_mb } => {
            format!("Memória comprometida {used_mb} de {limit_mb} MB (perto do limite)")
        }
        HardFaults { per_s, baseline } => {
            format!("O Windows leu memória do disco {per_s:.0} vezes/s (normalmente {baseline:.0})")
        }
        DiskActive { pct, hdd } => format!("Disco do jogo {pct:.0}% ocupado{}", if *hdd { " (HD)" } else { "" }),
        DiskQueue { q } => format!("{q:.1} pedidos esperando no disco"),
        CpuMaxCore { pct } => format!("Núcleo mais ocupado da CPU em {pct:.0}%"),
        CpuTotal { pct } => format!("Uso total da CPU {pct:.0}%"),
        CpuPerf { pct, baseline } => format!("A velocidade da CPU caiu para {pct:.0}% (normalmente {baseline:.0}%)"),
        BackgroundProc { name, cpu_pct, disk_mb_s, gpu_pct } => {
            if *gpu_pct >= 20.0 && *gpu_pct >= *cpu_pct {
                format!("{name} estava usando {gpu_pct:.0}% da placa de vídeo")
            } else if *cpu_pct >= 15.0 {
                format!("{name} estava usando {cpu_pct:.0}% da CPU")
            } else {
                format!("{name} estava lendo/gravando {disk_mb_s:.0} MB/s no disco")
            }
        }
        DriverReset => "O driver da NVIDIA travou e reiniciou".into(),
        HardwareError => "O Windows registrou um erro de hardware".into(),
    }
}

pub fn finding(f: &Finding) -> String {
    match f {
        Finding::OnIntegratedGpu => "O jogo rodou no vídeo integrado em vez da sua placa NVIDIA.".into(),
        Finding::GameCrashed { exception_code: Some(c) } => format!("O jogo travou e fechou (código de erro 0x{c:08X})."),
        Finding::GameCrashed { exception_code: None } => "O jogo travou e fechou.".into(),
        Finding::DriverReset => "O driver da NVIDIA travou e reiniciou durante a sessão.".into(),
        Finding::HardwareError => "O Windows registrou um erro de hardware durante a sessão.".into(),
        Finding::PcCrashed => "O PC inteiro travou ou reiniciou durante a sessão.".into(),
        Finding::GpuDataUnavailable => key(Key::GpuDataUnavailable).into(),
        Finding::Truncated => key(Key::ReportTruncated).into(),
        Finding::BackgroundGpu { name, avg_pct } => format!("{name} usou cerca de {avg_pct:.0}% da sua placa de vídeo enquanto você jogava."),
        Finding::BackgroundVram { name, avg_mb } => {
            format!("{name} ocupou cerca de {:.1} GB da sua memória de vídeo enquanto você jogava.", gb(*avg_mb))
        }
    }
}
