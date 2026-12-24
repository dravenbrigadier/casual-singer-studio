# Novità

## 1.0.0 (24 dicembre 2026)

- **Duetto.** Scegli chi canta ogni riga, o fai dividere la canzone al programma: una strofa o una riga a testa, i ritornelli insieme. Ognuno registra la sua parte quando vuole, sentendo l'altro in cuffia. Due colori, due voti, due posti sul palco del Mix.
- **Webcam nel video karaoke.** Ti riprende mentre canti e nel video sei sullo sfondo, con il testo sopra. In un duetto si vede chi sta cantando, e tutti e due quando cantate insieme. Si accende solo se lo chiedi tu, e le immagini restano sul computer.
- **Stili della voce** pronti: Naturale, Intima, Ballata, Radio, Dal vivo, Anni 80, Telefono. Nei ritornelli se ne può usare un altro.
- **Accordi** sopra le parole e nella corsia delle note, anche sulla TV. Seguono la tonalità e si correggono a mano.
- **I tuoi progressi**: i voti nel tempo, come viene ogni nota, le canzoni una per una. Restano anche se elimini una canzone.
- I tasti che non ci stanno sotto il testo vanno nel menù «Altro».
- Corretto: con una canzone aperta, un clic in un punto vuoto della scaletta la riapriva.

## 0.9.1 (23 dicembre 2026)

- **«Togli l'eco della stanza» rifatto da zero.** Il modello usato finora riconosce solo l'eco stereo: con un microfono normale, che è mono, impegnava a lungo la scheda video senza togliere quasi niente. Al suo posto c'è un metodo di calcolo (WPE più un filtro sulle code) fatto per un microfono solo. Gira sul processore in pochi secondi e non tocca la scheda video.
- Non serve più scaricare il modello dell'eco: quello vecchio (67 MB) si cancella da solo.

## 0.9.0 (23 dicembre 2026)

- **Decidi tu la lavorazione, anche prima di cantare.** Nella pagina Mix ogni passaggio si può spegnere, lasciare all'IA o regolare a mano: togliere l'eco della stanza, pulire dal rumore, equilibrio e dinamica, intonazione. Quello che è spento non viene proprio eseguito.
- Quello che hai scelto a mano resta: una ripresa nuova non lo cambia più.
- «Usa queste scelte anche per le altre canzoni» le applica alle canzoni nuove e a quelle non ancora cantate.
- Accenti a posto nei nomi dei file rovinati («CentocittÖ» diventa «Centocittà») e nei testi dei vecchi karaoke scritti con gli alfabeti di DOS e Mac.
- I tasti per esportare sono sotto il palco, sempre in vista.

## 0.8.1 (23 dicembre 2026)

- **Niente più gracchi in cuffia durante le lavorazioni**, per esempio mentre toglie l'eco della stanza. La strada veloce, che ha una scorta d'audio di pochi millesimi, si usa solo quando canti o ti ascolti in cuffia; per il resto la scorta è molto più ampia. Durante i passaggi pesanti la voce in cuffia va in pausa e torna da sola.
- Le lavorazioni lasciano la precedenza all'audio e all'interfaccia.
- In «Cuffia e microfono» compare quante volte l'audio si è interrotto, se succede.
- La correzione automatica del tempo poteva spostare la voce nel punto sbagliato e rovinare il voto: ora si applica solo se la ripresa migliora davvero.

## 0.8.0 (23 dicembre 2026)

- **Serata**: una coda di canzoni con il nome di chi canta. A fine canzone il voto finisce in classifica e si passa al prossimo; si può ripetere. La coda e la classifica restano anche se chiudi il programma.
- Sulla TV compaiono chi tocca, il voto, chi viene dopo e la classifica finale.
- **Video karaoke**: un file MP4 in Full HD con il testo che scorre a tempo, le note e il voto. Con la tua voce, oppure con la sola base per farlo cantare ad altri.
- Se il programma sta ancora lavorando una ripresa vecchia, il tasto rosso non aspetta più: si canta subito.

## 0.7.0 (23 dicembre 2026)

- **Il controcanto lo canti tu**: una seconda voce registrata sopra la prima, un tratto alla volta. Segui la linea scritta nel MIDI, una terza, una sesta oppure una linea libera; la puoi sentire in cuffia e vedere sullo schermo. Il programma la pulisce, la intona e la mette sul palco del mix. L'ultima registrazione si può annullare.
- **Testo sulla TV**: il tasto TV apre testo, melodia e voto a schermo intero su un secondo schermo. Tre luci avvisano quando attaccare dopo una pausa. Esc chiude, barra spaziatrice e `R` funzionano anche da lì.
- Nella pagina Canta la tua voce si vede sopra la melodia anche se la canti un'ottava sotto o sopra.

## 0.6.0 (23 dicembre 2026)

- **La tonalità giusta per te**: tieni una nota bassa e una alta, e per ogni canzone con la melodia il programma consiglia di quanto spostare la base.
- **Da ripassare**: accanto al punteggio compaiono le tre frasi riuscite peggio. Scegline una, o clicca una riga del testo, e **allenati**: la frase gira da sola, anche rallentata al 60, 75 o 90% senza cambiare tonalità, con un voto a ogni giro.
- **Rifare una sola frase**: parte la rincorsa con la tua voce di prima, ricanti il tratto e il resto della ripresa non cambia. Si riascolta subito, con il voto prima e dopo, e si può tornare com'era. La ripresa di partenza resta.

## 0.5.2 (22 dicembre 2026)

- Corretto: dopo l'aggiornamento il desktop e il menu Start mostravano ancora l'icona vecchia.

## 0.5.1 (22 dicembre 2026)

- All'avvio compaiono il logo e il nome del programma. Un clic o un tasto salta l'apertura.

## 0.5.0 (22 dicembre 2026)

- **Grafica nuova, «Palco»**, su tutte le pagine: testo grande al centro, note e voce sotto, comandi essenziali.
- **Mix sul palco**: trascini la base, la tua voce e i cori. In avanti si sentono più forte, indietro più piano; i cori anche a destra e a sinistra.
- La scaletta delle canzoni sostituisce lo scaffale. L'onda del brano è sempre in basso e ci si sposta con un clic.
- Volume della tua voce in cuffia e riverbero sono accanto al tasto rosso, che si allarga con il microfono.
- Nuova icona. Dopo aver mosso un cursore, spazio e `R` funzionano ancora.

## 0.4.0 (22 dicembre 2026)

- **Voce in cuffia quasi in tempo reale**: il programma usa WASAPI a bassa latenza, o in modo esclusivo se la scheda non offre di meglio. Nessun driver da installare. Il ritardo si legge nella pagina Registra, il percorso si sceglie nelle Impostazioni.
- **Riverbero in cuffia** mentre canti, con volume, quantità e ambiente. Non finisce nella registrazione.
- Nuovo ambiente **Freeverb**, in cuffia e nel mix.
- Cuffia e microfono non si riaprono più a ogni ascolto.

## 0.3.1 (22 dicembre 2026)

- Corretto: "Elimina" non cancellava canzoni, riprese e voci. Lo stesso difetto bloccava "Incolla un testo".
- Se un file è bloccato durante la cancellazione, la canzone resta in elenco e si può riprovare.

## 0.3.0 (22 dicembre 2026)

- **Controcanto dal MIDI**: la linea scritta per vocoder e armonizzatore, di solito sul canale 5, diventa una seconda voce cantata da te, fino a tre voci. È indipendente dalla melodia, si vede in ocra mentre canti e si regola nella pagina Cori.
- Le parti del MIDI si scelgono anche per numero di canale.

## 0.2.0 (22 dicembre 2026)

- **Karaoke MIDI**: file `.mid`, `.kar` e `.rmi`. Il testo arriva dal file, sillaba per sillaba. La melodia si riconosce da sola, o si sceglie, e diventa la guida per punteggio e intonazione. Velocità dal 50 al 150%; il cambio di tonalità risuona il MIDI, senza perdere qualità.
- **Canzoni da un link**: YouTube e altri siti, o l'indirizzo diretto di un file, con un componente facoltativo (yt-dlp).

## 0.1.0 (22 dicembre 2026)

Prima versione.

- **Canzoni**: toglie la voce da un brano (MP3, M4A, FLAC, WAV, AIFF, OGG) con una o due reti neurali, oppure conserva i cori; accetta anche basi già pronte. Riconosce tonalità, accordatura e tempo.
- **Testo a tempo**: trascrizione con Whisper, testo incollato e allineato, file LRC, correzione riga per riga.
- **Registrazione in cuffia**: allineata alla base con gli istanti reali di uscita e ingresso, misura del ritardo della cuffia, conteggio, ritorno della voce, melodia da seguire e nota cantata in tempo reale.
- **Punteggio** su intonazione, tempo e note cantate, frase per frase. Unione automatica delle frasi migliori di più riprese.
- **Intonazione**: segue la melodia originale, la tonalità o i semitoni; conserva timbro e vibrato; ogni nota si può spostare a mano. La base si alza o si abbassa fino a sei semitoni.
- **Cori**: sette voci aggiunte dentro la tonalità.
- **Timbro**: modello RVC della propria voce, con componente facoltativo.
- **Mix**: pulizia, eco della stanza, equilibrio, dinamica, ambiente, master a volume calibrato. «Ottimizza tutto» sceglie le regolazioni ascoltando la ripresa.
- **Esportazione** in MP3 a 320 kbit/s, FLAC e WAV.
- **Installer** senza permessi di amministratore e aggiornamento dalle Release di GitHub.
