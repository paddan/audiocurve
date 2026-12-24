# Åtgärdsplan för buggrapporten

> **För agenter:** använd `superpowers:subagent-driven-development` eller `superpowers:executing-plans` och ta en uppgift i taget. Stegen har kryssrutor (`- [ ]`).

**Mål:** rätta de 34 fynden i [buggrapporten](../../bug-report.md) och ett ytterligare fel som granskningen hittade, i en ordning där risk för hörsel och sparade profiler kommer först.

**Upplägg:** sju etapper, grupperade efter gemensam orsak. Varje etapp kan släppas för sig. Etapp 1–3 är de viktiga.

**Teknik:** Rust (`dsp/`, `core/`, `desktop/`), Swift (`AU/`, `Packages/AudioCurveCore`), Make.

**Status** · Granskad mot revision `7440e60` den 22 december 2026. Alla sju etapper är genomförda. Kvar är kontrollerna före släpp och det nya fyndet 37. Fynd 36 är åtgärdat men inte provat på riktig ljudhårdvara.

## Granskningens resultat

Rapporten stämmer. Inget fynd kunde avfärdas, alla 84 kodlänkar pekar rätt och testsviten ger samma resultat som rapporten anger (682 godkända, 0 fel). Fynden är kontrollerade med egna provkörningar, eftersom rapportens bevisarkiv inte ligger i repot.

| Kontroll | Fynd |
|---|---|
| Återskapat i körning | 1–5, 7–9, 15–18, 20–23, 26–28, 30, 31, 33, 34 |
| Delvis återskapat, resten bekräftat i koden | 6 (macOS-delen), 12 (själva avbrottet), 25 (AU-diagrammet), 29 (Swift) |
| Bekräftat enbart i koden | 10, 11, 13, 14, 19, 24, 32 |

**Inte kontrollerat:** riktig PipeWire, extern AU-värd, uppspelning på fysisk enhet och rapportens uppgift om 18 Rust- och 5 AU-kontroller i bevisarkivet.

### Ändrad prioritet

| Fynd | Rapporten | Här | Skäl |
|---|---|---|---|
| 1 | Kritisk | Mindre | Gäller de sista 16 samplen (0,33 ms) av övertoningen, som då är minst 99,4 % originalljud. Samma nivå släpps igenom avsiktligt direkt efteråt. |
| 3 | Kritisk | Större | Kräver att användaren trycker Save, och gränssnittet visar vilken profil som skrivs. |
| 4 | Kritisk | Större | Kräver utgångsbyte under en pågående dragning. Skrivningen sker däremot utan varning. |
| 9 | Större | Mindre | Testet avbryts och volymen återställs inom 2,1 s. Bara andra Rust-instanser syns. |
| 14 | Större | Mindre | Kräver 64 anslutningar utan att sinken hinner läsa. |
| 13 | Större | Större, tidigt | Värre än beskrivet: inte heller Av i AudioCurve ger ljudet tillbaka, bara att avsluta appen. |

### Nya fynd

- **5b. Den gamla utgången får den nya utgångens tak.** Vid varje byte får den ännu körande utgången den nya profilen och det nya taket tills den rivs, cirka 200 ms. Med taket 0,1 på A uppmättes 0,8168 på A, alltså 18 dB över. Till skillnad från fynd 5 krävs inga uteblivna anrop. Åtgärdas i 1.1.
- **29b.** Vid 54–56 tecken lyckas första kopian av en profil, men den andra misslyckas. Åtgärdas i 5.5.
- **35. README säger emot sig själv.** Avsnittet Download beskriver .deb, .rpm och AppImage, men längre ned står "There is no download for Linux yet". Åtgärdas i 7.5.
- **36. Volymtangenterna når inte enheten när det är tyst (Linux).** Med AudioCurve på och inget ljud som spelas rapporterar PipeWire 1.4.2 ingen volym för AudioCurves sink, och `wpctl set-volume` ändrar inte enheten. När ljud spelas fungerar det. Därför faller `volume_keys_on_audiocurve_reach_the_device_and_the_input_stays_at_unity`, även på koden före etapp 3. **Åtgärdat:** PipeWire varken rapporterar eller tillämpar en volym på en sink som aldrig har körts, eftersom dess kanalmixer skapas först vid start. Sinken körs nu från början (`node.always-process`) och får vila så snart den har körts en gång; volymen fungerar även sedan. Återskapat och provat mot PipeWire 1.4.7 med en simulerad enhet. I 1.0.5 finns felet inte. Inte provat på riktig ljudhårdvara.
- **37. AU:n och appen skriver över varandras tilldelningar.** AU:n läser `assignments.json` bara när den skapas, och appen bara vid start och utgångsbyte. Båda skriver sedan hela filen från sin egen kopia, så den andras tilldelningar försvinner. Återskapat åt båda hållen: efter en tilldelning i AU:n var appens tilldelning till en annan utgång borta, och efter en nivåändring i appen var AU:ns borta. Fanns före etapp 4. Inte åtgärdat. **Preciserat i etapp 7:** det kräver att båda använder samma mapp. I bruk gör de inte det: AU:n sparar i sin sandlåda (`~/Library/Containers/se.lindefors.audiocurve.AudioCurveAU`) och appen i `~/Library/Application Support/audiocurve`. Flera AU-instanser delar däremot sandlådan och läser filen bara när de skapas, så enligt koden kan de skriva över varandra. Det är inte provat.

## Gemensamma villkor

- Varje uppgift följer samma ordning: skriv testet, se det falla av rätt skäl, gör ändringen, kör testfilen och därefter `make test`, gör en commit (`fix(område): …`).
- Vyer i `AU/` använder `@ViewState`, aldrig `@State`.
- Ljudtråden får inte allokera eller låsa.
- Nya texter läggs in på alla åtta språk i `desktop/strings/Localizable.xcstrings` och, för AU:n, `AU/Localizable.xcstrings`.
- Ändra inte befintliga säkerhetstester för att få dem gröna.
- Provkör aldrig med hörapparaterna som utgång. Bara AirPods är valda under **Active on**.

## Särskilda risker

Lägen som rapporten inte tar upp men som åtgärderna lätt missar. Varje rad har ett test i den angivna uppgiften.

1. Byte A→B→A inom 200 ms: reglagen måste styra den motor som faktiskt spelar (1.1).
2. Utgången försvinner helt under en dragning eller ett test (1.2, 2.1).
3. Hörseltestet misslyckas efter att ljudvägen rivits: den måste byggas upp igen (2.3).
4. Enheten kommer tillbaka med annat antal kanaler än volymkopian har (2.2).
5. En äldre AU-session utan sparat käll-ID öppnas (4.2).

---

## Etapp 1. Utgångsbyte

### 1.1 Egen ljudmotor per utgång (fynd 5 och 5b)

**Filer:** `desktop/src/model/app.rs`, test i `desktop/tests/app_model.rs`.

**Gränssnitt:** `fn swap_engine(&mut self, now: Instant)` i `AppModel`. `refresh_outputs` får parametern `now: Instant`.

- [x] **Test** `the_old_route_keeps_its_params_until_teardown`: A har taket −20, B har −1. Spara `m.engine()` före bytet. 10 ms efter bytet ska `route_log` fortfarande sluta med `build:airpods`, den sparade motorns `last_params().mpo_dbfs` vara −20 och `m.engine()` ha −1.
- [x] **Test** `a_new_output_starts_silent`: impuls 0,90 vid sampel 180 på A, byt till B utan fler anrop, mata 1 024 tysta sampel. Toppvärdet på B ska vara exakt 0. Upprepa med anrop fram till rivningen.
- [x] **Test** `switching_back_within_the_coalescing_window_keeps_the_engine_live`: A→B→A inom 20 ms, vänta 500 ms, `c.pump(48_000)`. `m.engine().meters().in_rms_db[0]` ska vara över −60.
- [x] **Ändring:** `swap_engine` lägger en ny `Engine` med samma samplingsfrekvens och aktuella parametrar i `self.engine`, sätter `self.applied` och anropar `self.controller.invalidate(now)`. Anropa den i `refresh_outputs` efter `follow_output` när utgången bytts.

`invalidate` är nödvändigt. Utan det behåller kontrollern den gamla ljudvägen vid A→B→A, medan reglagen styr en motor som inte spelar. Lösningen är provkörd i en kopia: alla tre fallen ger rätt resultat, det tredje faller utan `invalidate`, och alla 249 befintliga desktoptester går igenom.

**Status: implementerat.** `swap_engine` tar ingen parameter; `refresh_outputs` anropar `invalidate` direkt efter. `reload_engine` använder samma funktion, så en omladdad motor behåller utgångens samplingsfrekvens i stället för att börja på 48 kHz. Inte provat med riktiga ljudenheter.

### 1.2 Avbryt dragning när profilen byts (fynd 4)

**Filer:** `desktop/src/model/editor.rs`, test i `desktop/tests/editing_input.rs` och `desktop/tests/app_model.rs`.

- [x] **Test** `loading_a_profile_cancels_the_drag`: börja dra vänster 1 kHz vid 0 dB HL, kör `load(b)`, dra till 40. B ska vara 0 dB HL. Gör samma sak med en dragning i Gain.
- [x] **Test** `an_output_switch_during_a_drag_leaves_both_profiles_alone`: byt utgång under dragningen och byt tillbaka. Läs A och B från disk: ingen av dem får ändras efter bytet. Upprepa när utgången försvinner (`set_outputs(.., None)`): dragningen fortsätter då på A, eftersom profilen inte byts.
- [x] **Ändring:** `clear_selection` sätter även `self.drag = None`.

**Status: implementerat.** Testet i `editing_input.rs` är delat i två: `loading_a_profile_cancels_a_point_drag` och `loading_a_profile_cancels_a_trim_drag`. I `app_model.rs` heter testet `an_output_switch_during_a_drag_leaves_the_new_profile_alone`, och fallet när utgången försvinner har ett eget, `a_drag_goes_on_when_the_output_disappears`. En dragning avslutas även när en ny tom profil skapas.

### 1.3 Inga försök med gamla förutsättningar (fynd 15)

**Filer:** `core/src/route/controller.rs`, test i `core/tests/route_controller.rs`.

- [x] **Test** `a_pending_retry_is_dropped_when_inputs_change`: första bygget misslyckas vid 200 ms, `enabled = false` vid 650 ms, `tick` vid 701 ms. Inget bygge får ske. Upprepa med annan utgång (bara den nya byggs) och med `testing = true`.
- [x] **Ändring:** `schedule_apply` sätter `self.retry = None` innan den kontrollerar `apply_at`. Den schemalagda körningen bygger själv om det behövs, med ett nytt försök i reserv.

**Status: implementerat.** Testet är delat i tre: `turning_off_drops_a_pending_retry`, `a_hearing_test_drops_a_pending_retry` och `another_output_drops_a_pending_retry_and_is_built_itself`.

---

## Etapp 2. Hörseltestets start och volym

Målet är en enda startordning: rätt enhet → andra instanser → riv ljudvägen → kontrollera igen → starta tongeneratorn → spara volymen → höj.

### 2.1 Starta på den enhet som visas (fynd 2)

**Filer:** `desktop/src/ui/hearing_test.rs`, `desktop/src/model/app.rs`, test i `desktop/tests/ui_hearing_settings.rs`.

**Gränssnitt:** `AppModel::hearing_start_on(&mut self, uid: &str, now: Instant)`. `hearing_start(now)` finns kvar och anropar den med aktuell utgång.

- [x] **Test** `the_intro_names_the_current_output_after_a_switch`: starta på AirPods, byt till högtalarna. Rubriken ska vara `Output: Mac Studio Speakers`. Upprepa när utgången försvinner: ingen enhet visas och Start är avstängd.
- [x] **Test** `start_on_another_output_than_shown_does_nothing`: `hearing_start_on("airpods", t)` när högtalarna är aktuella. `volume_log` ska vara tom och fasen `Intro`.
- [x] **Ändring:** i `View::read` visar `Phase::Intro` alltid aktuell utgång. Övriga faser visar testets enhet. `View` får `output_uid`, som Start skickar med. `hearing_start_on` läser om utgångarna och avbryter om `uid` inte är aktuell.

**Status: implementerat.** `start_on_another_output_than_shown_does_nothing` klickar på Start i vyn efter att systemet bytt utgång men innan appen hört det.

### 2.2 Höj bara det som är sparat (fynd 6)

**Filer:** `core/src/store/mod.rs`, `desktop/src/platform/mod.rs`, `platform/{macos,linux}/volume.rs`, `platform/fake.rs`, `desktop/src/model/hearing.rs`, test i `core/tests/volume_snapshot.rs` och `desktop/tests/hearing_session.rs`.

**Gränssnitt:**
- `ProfileStore::save_pending_volume(&self, s: VolumeSnapshot) -> Result<VolumeSnapshot, StoreError>` returnerar den sammanslagna kopia som skrevs.
- `Volume::set_max(&mut self, s: &VolumeSnapshot) -> bool` höjer exakt elementen i `s.scalars`.

- [x] **Test** `a_failed_volume_backup_stops_the_start`: skapa en katalog som heter `pending-volume.json` och starta. Fasen ska vara `Intro`, `stop_reason` `VolumeNotSet` och `volume_log` sakna `max:`.
- [x] **Test** `only_saved_elements_are_raised`: kopian har element 1, enheten har 1 och 2. `set_max` returnerar `false` och element 2 är orört.
- [x] **Ändring:** `raise_volume` går till manuell volym bara när `is_settable` är `false`. Saknad kopia eller skrivfel på en inställbar enhet ger `false`. Båda plattformarna kontrollerar att enhetens inställbara element är desamma som i kopian innan något skrivs. På Linux räknas kanalelementen; element 0 är medelvärdet.

**Status: implementerat.** Jämförelsen ligger i `VolumeSnapshot::has_exactly` i core och används av båda plattformarna. Tillkommit: `a_volume_that_cannot_be_read_stops_the_start` och `every_channel_is_raised_and_gets_its_own_volume_back`. En enhet på macOS med en inställbar kanal som aldrig går att läsa nekas nu; tidigare hoppades kanalen över. På Linux är höjning och återställning provade mot PipeWire 1.4.2 (etapp 3), men nekandet när kanalerna inte stämmer bara mot ersättningstyper.

### 2.3 Riv ljudvägen före volymhöjningen (fynd 7 och 9)

**Bygger på:** 2.1, 2.2.

**Filer:** `core/src/route/controller.rs`, `desktop/src/model/app.rs`, `desktop/src/platform/fake.rs`, test i `core/tests/route_controller.rs` och `desktop/tests/hearing_session.rs`.

**Gränssnitt:**
- `RouteController::apply_now(&mut self, now: Instant) -> RouteEvents` kör den väntande ändringen direkt.
- `AppModel::refresh_peers(&mut self)` skriver egen heartbeat och läser andras. `heartbeat` anropar den.
- `FakeControl::event_log()` ska även innehålla `build:` och `teardown:`.

- [x] **Test** `the_route_is_torn_down_before_the_volume_is_raised`: starta vid 250 ms med körande ljudväg. I `event_log` ska `teardown:airpods` komma före `max:airpods`.
- [x] **Test** `a_peer_that_just_appeared_blocks_start_and_resume`: skriv en färsk heartbeat från ett annat pid efter att introt öppnats. Start ger ingen volymhöjning. En heartbeat äldre än gränsen i `InstanceHeartbeat::live` blockerar inte.
- [x] **Test** `a_failed_start_brings_the_route_back`: `fail_next_tone_starts(1)`. Efter 500 ms ska ljudvägen vara byggd igen och `testing` vara `false`.
- [x] **Ändring:** `hearing_start_on` gör i ordning `refresh_peers`, `may_start`, `restore_pending_volumes`, `testing = true` + `sync_inputs` + `apply_now`, `may_start` igen och `start`. Faller den andra kontrollen återställs `testing`. `hearing_resume` börjar med `refresh_peers`.

**Status: implementerat.** Alla kontroller, även av utgången, görs om efter rivningen (`may_start_on`). `hearing_resume` läser också om utgången och stoppar testet om den eller en annan instans ändrats. Loggen skriver `route:build:` och `route:teardown:`. Testet för andra instanser är delat i tre: `a_peer_that_just_appeared_blocks_the_start`, `a_peer_that_just_appeared_stops_the_test_on_resume` och `a_stale_peer_does_not_block_the_start`. Tillkommit: `sound_that_starts_during_the_teardown_stops_the_start`, `an_output_switch_during_the_teardown_stops_the_start` och `resume_on_another_output_stops_the_test`.

### 2.4 Pausa när utgången tystas (fynd 8)

**Filer:** `desktop/src/model/hearing.rs`, `desktop/src/ui/hearing_test.rs`, test i `desktop/tests/hearing_session.rs`.

**Gränssnitt:** `PauseReason::Muted`.

- [x] **Test** `muting_pauses_and_repeats_the_presentation`: tysta under en ton och, i en andra körning, under svarsfönstret. Fasen ska bli `Paused(Muted)` och volymen återställas. Efter att ljudet slagits på och testet återupptagits ska samma ton, nivå och öra spelas igen.
- [x] **Ändring:** den körande grenen i `check_environment` läser `env.volume.is_muted(&uid)`. Kontrollera även precis innan `answer` räknar en missad ton, så att en tystning mellan två kontroller inte hinner räknas. Pausvyn har redan texten.

**Status: implementerat.** Tystningen kontrolleras inför varje steg (ton, svarsfönster, svar), så ingen ton spelas heller till en tystad utgång. Testet är delat i `muting_during_a_tone_pauses_and_repeats_it`, `muting_during_the_response_window_is_not_a_missed_tone` och `no_tone_is_played_to_a_muted_output`. En tystning som både börjar och slutar mellan två steg upptäcks inte.

---

## Etapp 3. Linux: ljudet ska alltid komma tillbaka

De virtuella Linuxmaskinerna finns inte längre. Testerna kördes i stället i en Podman-container (Debian 13, PipeWire 1.4.2, WirePlumber 0.5.8) med kärnans tysta ljudkort `snd-dummy`: `AUDIOCURVE_HW_TESTS=1 cargo test --test linux_route -- --test-threads=1`. Containern saknar skrivbord och riktiga ljudenheter.

### 3.1 Lämna tillbaka standardutgången vid varje misslyckad anslutning (fynd 13 och 14)

**Filer:** `desktop/src/platform/linux/sink.rs`, `desktop/src/platform/linux/pw.rs`, test i `desktop/tests/linux_route.rs`.

**Gränssnitt:** `fn fail_connect(&mut self, route_id: Uuid)` i `SinkOwner`. `Cmd::FailNextConnects(u32)`, `#[doc(hidden)]`, används bara av tester.

- [x] **Test** `two_failed_connects_give_the_default_back`: ta över standardutgången och låt två anslutningar misslyckas. Inom 1 s ska användarens egen standardutgång vara vald och journalen vara tömd.
- [x] **Test** `a_successful_retry_keeps_our_sink`: ett misslyckande följt av en lyckad anslutning. AudioCurve ska fortfarande vara standard efter 1 s.
- [x] **Ändring:** `fail_connect` nollställer `out`, `out_target` och `playing_to`, sätter `release_at = now + RELEASE_GRACE` om sinken finns och skickar `RenderFailed`. Använd den när `create_out` misslyckas och när `handoff.push` misslyckas. I det senare fallet skapas ingen utström.

**Avgränsning:** rapporten vill också upptäcka uteblivna anrop på en aktiv länk. Det ingår inte. PipeWire slutar legitimt anropa när en nod vilar, så en sådan kontroll riskerar onödiga ombyggnader. Ta upp det igen om felet observeras.

**Status: implementerat.** Avvikelser: `fail_connect` tar även utgångens `uid` och behåller den i `playing_to` tills standardutgången lämnas tillbaka. Annars ser det ut som att utgången försvunnit, och profilen laddas om. `release_at` sätts också när sinken saknas. När `handoff.push` misslyckas tas sinken bort, så att nästa försök får en ny; annars hade även det misslyckats. Tillkommit: `a_sink_that_stopped_reading_is_replaced`.

### 3.2 Behåll volymkopian medan PipeWire är nere (fynd 12)

**Filer:** `desktop/src/platform/mod.rs`, `platform/linux/{pw,volume}.rs`, `platform/fake.rs`, `desktop/src/model/{app,hearing}.rs`, test i `desktop/tests/hearing_session.rs` och `desktop/tests/linux_volume.rs`.

**Gränssnitt:** `Volume::is_ready(&self) -> bool`, standardvärde `true`. `FakeControl::set_volume_ready(bool)`.

- [x] **Test** `an_outage_does_not_use_up_restore_attempts`: avsluta testet med `set_volume_ready(false)` och gå fram 16 s. Kopian ska finnas kvar med `failed_attempts == 0`. Efter `set_volume_ready(true)` ska `restore:airpods` komma inom 2 s.
- [x] **Test mot PipeWire** `volume_survives_a_15_second_outage`: stoppa PipeWire i 15 s. Originalvolymen ska vara tillbaka efteråt.
- [x] **Ändring:** `restore_pending_volumes` och `HearingSession::restore_volume` lämnar kopian orörd när `is_ready` är `false`. På Linux är den `false` från att anslutningen bryts tills den nya sessionens graf är läst.

**Status: implementerat.** Kontrollen ligger i `restore_pending`, som båda använder. `volume_survives_a_15_second_outage` kontrollerar också att volymen står kvar 3 s efter återställningen.

---

## Etapp 4. Audio Unit

### 4.1 Testkörning för AU:n

I dag saknar `AU/` egna tester. Granskningen kunde ändå köra AU:n i ett fristående program mot en tillfällig profilmapp.

**Filer:** ny `AU/Tests/main.swift`, `Makefile`, `project.yml` (uteslut `AU/Tests`), `AU/AudioCurveAudioUnit.swift`.

**Gränssnitt:** `AudioCurveAudioUnit.storeFactory: () -> ProfileStore`, statisk, standardvärde `ProfileStore.standard`. `make test-au` bygger `AU/*.swift`, `AU/UI/*.swift` och testfilen till ett program och kör det. `make test` anropar `test-au` på macOS.

- [x] **Test:** programmet skapar AU:n mot en tillfällig mapp, renderar 60 block om 512 sampel och kontrollerar att en direkt skrivning av Output gain till −24 dB ger −24 ± 0,1 dB. Avslutar med kod 1 vid fel.

**Status: implementerat.** 18 tester, som också kan köras var för sig med namnet som argument. Allt renderas i minnet, så inget spelas upp. Tillkommit: Makefilen bygger om Swiftmodulen när SDK:n har bytt version (annars stoppar `swiftc`), och `release.yml` kör `make test-au`.

### 4.2 Rätt källprofil efter återställning (fynd 3)

**Filer:** `Packages/AudioCurveCore/Sources/AudioCurveCore/PluginState.swift`, `AU/AudioCurveAudioUnit.swift`, test i `PluginStateTests.swift` och `AU/Tests/main.swift`.

**Gränssnitt:** `PluginState.sourceID: UUID?`, versionen är fortfarande 1. `PluginState.resolve(host: PluginState, current: WorkingCopy?, exists: (UUID) -> Bool) -> WorkingCopy?`.

- [x] **Test** i `PluginStateTests`: värdprofil med känt ID behåller ID:t, värdprofil med okänt eller saknat ID ger `sourceID == nil`, tomt värdtillstånd behåller både profil och ID, och JSON utan `sourceID` går att avkoda.
- [x] **Test** i AU-programmet: A är arbetskopia. Återställ profil B med `leftTrimDB[3] = 15` utan ID, före och efter att editorn öppnats. `save()` ska returnera `false`, så att gränssnittet frågar efter namn, och A på disk ska vara oförändrad.
- [x] **Ändring:** `fullState` skriver `sourceID`. Återställningen sätter `sourceID` före `profile` på huvudkön, eftersom editorn läser ID:t när profilen ändras.

**Status: implementerat.** `sourceID` sätts inte före `profile` på huvudkön, utan båda byts samtidigt under samma lås. Då kan varken editorn eller en värd som läser `fullState` från en annan tråd se den nya profilen med den gamla källan. En session som är sparad före den här versionen saknar ID och visas som osparad tills den sparats. Samma regel finns i Rustversionen, `core/src/plugin_state.rs`.

### 4.3 Ta bort den oanvända värdkanalen (fynd 18)

**Filer:** ta bort `PluginChannel.swift` och `PluginChannelTests.swift`. Ändra `AU/AudioCurveAudioUnit.swift` och `AU/PluginViewModel.swift`.

Kanalen fanns för den gamla Swift-appen. I repot används den bara av AU:n själv och testerna.

- [x] **Test** i AU-programmet: spara två profiler och ladda en. Varken `fullState` eller `fullStateForDocument` får innehålla den andra profilens namn eller UUID, eller något enhets-ID.
- [x] **Ändring:** ta bort `channelStatus`, `statusSnapshot`, `run(_:)` och det som bara nås när `isAppInstance` är sant. Gamla sessioner som innehåller nyckeln ska fortfarande gå att öppna.

**Status: implementerat.** Även den oanvända texten "Unsaved" är borttagen ur AU:ns strängkatalog. `PluginViewModel.swift` behövde inte ändras. `OutputSwitch` och `OutputAssignments.setLevels` i Swiftpaketet används nu bara av sina egna tester och är kvar.

### 4.4 Schemalagda parameterändringar (fynd 17)

**Filer:** `AU/AudioCurveAudioUnit.swift`, ny `AU/ParameterEventQueue.swift`, test i `AU/Tests/main.swift`.

**Rekommendation:** låt renderblocket lägga händelserna i en låsfri kö som töms på huvudkön, samma väg som en direkt skrivning. Slutvärdet blir rätt i vanliga värdar, men tidpunkten är inte exakt på samplet, och vid offlinerendering kan ändringen komma för sent. Exakt tid kräver att nivåparametrarna kan ändras från ljudtråden i kärnan. Det arbetet är större, och AU:n ska ändå flyttas till Rust med nih-plug. Välj den större lösningen nu bara om AU:n används med automation eller offlinerendering i en DAW.

- [x] **Test:** skicka −24 dB som omedelbar händelse, som händelse vid sampel 5 248 och som ramp. När huvudkön har tömts och ytterligare 0,5 s renderats ska nivån vara −24 ± 0,1 dB och parametern visa −24.
- [x] **Ändring:** kön är förallokerad med 256 platser. En ramp går till sitt slutvärde. Är kön full behålls det senaste värdet per parameter.

**Status: implementerat** enligt rekommendationen. I stället för en kö med 256 platser sparas det senaste värdet per parameter, så den kan inte bli full. Renderblocket väcker huvudkön bara när det finns ändringar. Tillkommit: tester för flera hundra ändringar i samma block, okänd parameter och att renderblocket inte allokerar. Inte provat i en extern värd.

### 4.5 Diagram efter verklig inställning (fynd 25)

**Filer:** `core/src/fitting.rs`, `desktop/src/ui/gain.rs`, `FittingRule.swift`, `AU/PluginViewModel.swift`, test i `core/tests/fitting_rule.rs`, `desktop/tests/ui_plots.rs` och `FittingRuleTests.swift`.

**Gränssnitt:** `fitting::effective(b: [BandFitting; BAND_COUNT], compression: bool) -> [BandFitting; BAND_COUNT]`. I Swift `FittingRule.effective(_:compression:)`.

- [x] **Test:** 60 dB HL vid 1 kHz, Speech, Strength 100 %. Med kompression av ska diagrammet visa 15 dB för både svagt och starkt ljud, med kompression på 36 och 15 dB. Värdena ska vara desamma som i `Params`.
- [x] **Ändring:** `params` och båda diagrammen använder `effective`.

**Status: implementerat.** Appens test läser diagrammets etikett, och ett test i `gain.rs` jämför markörerna för svagt, medelstarkt och starkt ljud med `Params`.

---

## Etapp 5. Tillförlitlighet i appen

### 5.1 Räkna bara toner som har spelats (fynd 10 och 11)

**Filer:** `desktop/src/platform/mod.rs`, `platform/macos/{hal,tone}.rs`, `platform/linux/tone.rs`, `platform/fake.rs`, `desktop/src/model/hearing.rs`, test i `desktop/tests/hearing_session.rs` och `desktop/tests/macos_tone.rs`.

**Gränssnitt:**
- `TestTone::tones_rendered(&self) -> u64`: antal toner, inklusive tysta kontroller, som ljudtråden spelat klart.
- `TestTone::start` returnerar `Ok` först efter det första ljudanropet, annars `Err` efter 2 s.
- `hal::usable_channels(buffers: &[u32]) -> u32`.
- `FakeControl::stall_tones(bool)`.

- [x] **Test** `a_tone_that_never_rendered_is_not_a_miss`: `stall_tones(true)` och 5 s framåt. Testet ska stoppa med `GeneratorStopped`, volymen återställas och ingen ny nivå begäras.
- [x] **Test** `usable_channels`: `[1]` ger 1, `[2]` ger 2, `[1, 1]` ger 2. En enhet med färre än 2 kanaler ger `Err` från `start`, alltså före volymhöjningen.
- [x] **Ändring:** svarsfönstret öppnas när `tones_rendered` ökat. Har det inte skett 1 s efter tonens beräknade slut stoppas testet. På Linux räknas bara `Streaming` som spelande. macOS lyssnar även på `kAudioDevicePropertyStreamConfiguration`.
- [ ] **Kontroll på hårdvara:** AirPods, eftersom Bluetooth kan starta långsamt. Avgör om väntetiden räcker.
- [x] **Kontroll av monoutgång på Linux:** höger örats toner försvann helt men räknades som spelade. `start` nekar nu utgångar med färre än 2 kanaler även där.

**Status: implementerat.** Linuxdelen är körd mot PipeWire 1.4.2 i en container med ett tyst ljudkort, inte på en dator med Linux. AirPods återstår. Avvikelser: `tones_rendered` blev `is_tone_finished()`, som gäller just den senast begärda tonen. En räknare kunde ha ökat av föregående ton. macOS väntar 3 s i stället för 2 på det första ljudanropet, eftersom Bluetooth enligt den tidigare hårdvarutestningen tar omkring 1,5 s. Svarsfönstret räknas från när tonen har spelats klart, inte från det beräknade slutet.

### 5.2 På ska alltid försöka igen (fynd 28)

**Filer:** `core/src/route/controller.rs`, `desktop/src/model/app.rs`, test i `desktop/tests/app_model.rs`.

**Gränssnitt:** `RouteController::is_plugin_latched(&self) -> bool`.

- [x] **Test** `turning_on_retries_a_failed_engine_however_slowly`: två fel, Av, vänta 201 ms, På. Tillståndet ska vara `Running` inom 500 ms. Utan omkoppling får inget nytt försök göras på 30 s.
- [x] **Ändring:** `set_enabled(true)` kontrollerar spärren i stället för det synliga tillståndet.

**Status: implementerat.** Testet provar Av i 0, 100, 201 och 5 000 ms.

### 5.3 Auto level kräver färska värden (fynd 16)

**Bygger på:** 1.1.

**Filer:** `desktop/src/engine.rs`, `desktop/src/model/{auto_level,app}.rs`, test i `desktop/tests/auto_level_restore.rs`.

**Gränssnitt:** `Engine::frames_processed(&self) -> u64`, en `AtomicU64` som ökas i `process`.

- [x] **Test** `auto_level_needs_a_running_route`: ljudvägen av, starta mätningen och gå fram 4 s. Förstärkningen ska vara kvar på −20 och läget `Idle`.
- [x] **Test** `auto_level_stops_when_the_output_or_settings_change`: byt utgång, profil respektive Input level efter 1 s. Förstärkningen ska vara oförändrad.
- [x] **Ändring:** en mätpunkt räknas bara om `frames_processed` ökat. Mätningen avbryts efter 500 ms utan nya sampel, eller om motorn, profilen eller nivåerna ändras.

**Status: implementerat.** Mätningen avbryts när motorn eller någon av motorns parametrar ändras, alltså även av Bypass. Avvikelse: om ljudvägen är igång men inget ljud kommer visas "Too quiet – play something" i stället för `Idle`.

### 5.4 Visa misslyckade sparningar och rensa döda val (fynd 20 och 34)

**Filer:** `core/src/store/mod.rs`, `desktop/src/model/{app,hearing}.rs`, `desktop/src/ui/{profile_menu,hearing_test}.rs`, test i `desktop/tests/app_model.rs`, `menu_model.rs` och `hearing_session.rs`.

**Gränssnitt:** `save_assignments` och `save_active_outputs` returnerar `Result<(), StoreError>`. `AppModel::delete_profile(&mut self, id: Uuid)`. `Phase::AssignFailed`.

- [x] **Test** `a_failed_assignment_is_reported_and_not_kept`: skapa en katalog som heter `assignments.json` och tilldela. `m.assignments` ska vara oförändrad och `editor.error` satt.
- [x] **Test** `a_measured_profile_can_be_assigned_again`: samma fel vid sparning av hörseltestet ger `AssignFailed`. Efter att katalogen tagits bort och Retry valts finns exakt en ny profil, och den är tilldelad.
- [x] **Test** `deleting_an_assigned_profile_checks_the_dash`: exakt ett val är ikryssat, `—`, både direkt och efter omstart. Utgångens nivåer finns kvar.
- [x] **Ändring:** gränssnittet tar bort profiler via `delete_profile`, som även rensar tilldelningarna. Tilldelningar rensas också vid inläsning. Om nivåerna inte kan sparas behålls de i minnet, felet visas en gång och sparningen försöks igen.

**Status: implementerat.** Misslyckade nivåsparningar försöks igen var 2:a sekund och vid avslut. Tillkommit: ett val i Active on som inte kan sparas gäller ändå direkt, felet visas och sparningen försöks igen. Annars skulle en utgång inte gå att stänga av när disken är full. I `AssignFailed` är namnet låst, eftersom profilen redan är sparad, och Discard heter Close. Två nya texter finns på alla åtta språk.

### 5.5 Kopiera profiler med långa namn (fynd 29 och 29b)

**Filer:** `core/src/store/{mod,names}.rs`, `ProfileStore.swift`, test i `core/tests/profile_store.rs` och `ProfileStoreTests.swift`.

- [x] **Test:** namn med 54, 55, 56 och 60 tecken kopieras två gånger. Alla fyra namn ska vara unika, högst 60 tecken och sluta med ` copy` respektive ` copy 2`. Lägg till ett fall där `copy_name` sätter texten före namnet.
- [x] **Ändring:** är kandidaten längre än 60 tecken kortas basnamnet med överskottet och kandidaten skapas på nytt, före kontrollen av upptagna namn.

**Status: implementerat** i Rust och Swift.

---

## Etapp 6. DSP

### 6.1 Skydd per sampel (fynd 1 och 21)

**Filer:** `dsp/src/kernel.rs`, `dsp/src/limiter.rs`, test i `dsp/tests/sample_rates.rs` och `dsp/tests/kernel.rs`.

**Gränssnitt:** `Limiter::process_protected(&mut self, l, r, ceiling_dbfs: f64, link: &[f32], protect: &[bool])`, `pub(crate)`.

- [x] **Test** `the_ceiling_holds_to_the_last_mixed_sample`: impuls 0,95 vid `round(0,050·fs) − 2 − round(0,003·fs)`, taket −20 dBFS. Alla fem samplingsfrekvenser, blockstorlekarna 128, 240, 480, 512, 600, 800 och 10 ms, både `active = 0` och bypass. Utvärdet ska vara högst 0,1.
- [x] **Test** `starting_in_bypass_is_transparent_at_every_block_size`: impuls 0,85 vid sampel 10, block 64–4 096, även efter `reset`. Sampel 410 ska vara 0,85.
- [x] **Ändring:**
  - `Activity::mix` fyller en förallokerad `Vec<bool>`. Ett sampel är skyddat när `active` är sant, när `k > 0` och under ytterligare `round(0,003·fs)` sampel efter övertoningen. Förlängningen gör att allt ljud som kommit in under de 50 ms går ut under taket.
  - Limitern fördröjer flaggan `TP_DELAY` sampel och väljer både klippnivå och `c_guard`/`k0` efter den fördröjda flaggan.
  - `reset` nollställer båda. `fully_dry` ersätts.

Provkört i en kopia: båda felen är borta och alla 120 befintliga dsp-tester är gröna. Utan förlängningen faller `ceiling_holds_through_the_fade_to_inactive` med −19,8 dBFS. Kör `cargo test --release --test bench -- --ignored` före och efter, eftersom beslutet nu tas per sampel.

**Status: implementerat.** Avvikelser: skyddet varar ett sampel längre än planen säger, eftersom övertoningens sista sampel redan är helt torrt. Provkörningens variant slutade två sampel för tidigt, och testet prövar därför också det sista samplet som kommer in under de 50 ms. Flaggan sparas även när limitern är avstängd. Annars skulle en limiter som slås på i bypass ändra ljudet (`turning_the_limiter_on_or_off_in_bypass_changes_nothing`). Hastigheten är oförändrad: cirka 355 µs per block om 512 sampel före och efter, av en budget på 1 067 µs.

### 6.2 Rätt mätare (fynd 22 och 30)

**Bygger på:** 6.1.

**Filer:** `dsp/src/kernel.rs`, `dsp/src/meters.rs`, test i `dsp/tests/meters.rs`.

- [x] **Test** `safety_is_zero_in_bypass`: sinus 1 kHz med amplitud 0,85 i 3 s i bypass, taket −20. Reduktionen ska vara under 0,1 dB i båda öronen.
- [x] **Test** `reset_clears_the_level_meters`: 5 000 sampel på 0,4, `reset`, 512 nollor. Mätarna ska visa samma värden som en ny kärna.
- [x] **Ändring:** bandens reduktion räknas bara med när något sampel i blocket är skyddat. Limiterns egen reduktion räknas alltid, eftersom den påverkar utsignalen medan den släpper. `reset` nollställer `in_meter` och `out_meter`.

**Status: implementerat.** Testet av Safety prövar både start i bypass och byte till bypass.

### 6.3 Säkert gränssnitt för parameterbufferten (fynd 19)

**Filer:** `dsp/src/triple.rs`, `dsp/src/kernel.rs`, test i `dsp/tests/triple.rs`.

- [x] **Test** `concurrent_set_params_never_tears`: två trådar anropar `Handle::set_params` med var sitt block medan en tredje kör `process`. Varje läst block ska vara ett av de två.
- [x] **Ändring:** `TripleBuffer::read` och `write` blir `unsafe fn` med dokumenterat kontrakt. `Handle` får `writer: Mutex<()>`, som `set_params` håller. Ljudtråden tar aldrig låset.

**Status: implementerat.** Avvikelse: testet ligger i `dsp/src/kernel.rs` och läser bufferten direkt i stället för via `process`, eftersom ett sönderblandat block då syns exakt. Utan låset blev 59 425 läsningar fel. Inget anrop till `set_params` görs från ljudtråden, varken i skrivbordsappen eller i AU:n.

---

## Etapp 7. Gränssnitt, bygge och dokumentation

### 7.1 Resultatvyn får plats (fynd 27)

**Filer:** `desktop/src/ui/hearing_test.rs`, test i `desktop/tests/ui_hearing_settings.rs`.

- [x] **Test** `save_and_discard_stay_visible`: 720×750, manuell volym, alla 8 varningar, alla språk, både `Done` och `SaveFailed`. Knapparnas nederkant ska vara högst 750.
- [x] **Ändring:** diagram och varningar läggs i en `ScrollArea`. Namnfältet och knapparna ligger fast under den.

**Status: implementerat.** Testet prövar också `AssignFailed` och ett långt utgångsnamn. Där hamnade knappen Stäng utanför fönstrets högerkant på finska och franska, så felraden ligger nu på en egen rad ovanför knapparna. Före ändringen låg knapparnas nederkant på 754 på tyska.

### 7.2 Slå på från fönstret och visa Bypass (fynd 26 och 31)

**Filer:** `desktop/src/ui/main_window.rs`, `desktop/src/model/{status,menu}.rs`, test i `desktop/tests/ui_main_window.rs` och `menu_model.rs`.

**Gränssnitt:** `tray_icon_for(route, enabled, testing, bypass)`.

- [x] **Test** `the_window_can_turn_audiocurve_on`: sparat Av och `set_tray_available(false)`. Kryssrutan **AudioCurve on** syns i fönstret, slår på behandlingen, och valet finns kvar efter omstart.
- [x] **Test** `bypass_is_not_shown_as_active`: körande ljudväg med bypass ger texten `Bypass – AirPods Pro`, `Tone::Neutral` och ikonen `Inactive`.
- [x] **Ändring:** kryssrutan visas bara när AudioCurve är av och använder den befintliga texten. `Bypass – %@` är en ny text.

**Status: implementerat.** Bypass syns också i menyns statusrad. Kryssrutan finns kvar i fönstret under ett hörseltest, precis som i menyn.

### 7.3 Rätt version i hörseltestet (fynd 32)

**Filer:** `desktop/build.rs`, `desktop/src/lib.rs`, `desktop/src/model/hearing.rs`, `Makefile`, `scripts/package-linux.sh`, `scripts/check-bundle.sh`.

**Gränssnitt:** `audiocurve_app::VERSION: &str`, från miljövariabeln `AUDIOCURVE_VERSION` vid bygget, annars `"dev"`.

- [x] **Test:** `AUDIOCURVE_VERSION=9.9.9 cargo test --test hearing_session` med ett test som jämför `record.app_version` med `VERSION`. `audiocurve --version` skriver ut versionen, och `check-bundle.sh` jämför den med `CFBundleShortVersionString`.
- [x] **Ändring:** `build.rs` skriver `cargo:rerun-if-env-changed=AUDIOCURVE_VERSION`. Makefile och Linuxskriptet skickar med versionen till `cargo build`.

**Status: implementerat.** `--version` skriver `AudioCurve <version>` och avslutar innan appen rör ljudet eller profilerna. `check-bundle.sh` letar först efter texten i binären, eftersom en äldre app skulle starta i stället för att svara, och jämför även AU:ns version. Testet i `lifecycle.rs` prövar flaggan utan att starta binären, eftersom en trasig flagga annars skulle starta appen på riktigt. `test-linux-packages.sh` kontrollerar att paketens binär har en version. Linuxskripten är bara kontrollerade med `bash -n`, inte körda.

### 7.4 Versionsbyte bygger om paketet (fynd 33)

**Bygger på:** 7.3.

**Filer:** `Makefile`.

- [x] **Test:** kör `make release ARCHS=arm64` och sedan samma kommando med `MARKETING_VERSION=123.456.789`. `plutil -extract CFBundleShortVersionString raw` på app och tillägg ska ge `123.456.789`. En tredje körning utan ändring bygger inte om.
- [x] **Ändring:** en fil i `$(BUILD_DIR)` innehåller version, byggnummer och `ARCHS` och skrivs om bara när innehållet ändras. `$(STAMP)` och appens binär beror på den.

**Status: implementerat.** Kontrollerat i en egen byggmapp: ny version och nytt byggnummer bygger om, samma igen bygger inte om, och tillbaka till standardversionen bygger om. Avvikelse: filen skrivs en sekund senare när den ändras. `make` 3.81 på macOS jämför hela sekunder, och utan väntan missades ett versionsbyte direkt efter ett bygge.

### 7.5 Dokumentation (fynd 23, 24 och 35)

**Filer:** `README.md`, `desktop/README.md`.

- [x] README: appen och AU:n har skilda profiler. Hörseltestet och varningen för dubbel behandling ser bara andra instanser av appen, inte AU:n. Ändra raderna under **Hearing test** och **Other audio apps**.
- [x] README: ta bort "There is no download for Linux yet" och hänvisa till avsnittet Download. Version 2.2.0 har publicerats med .deb, .rpm och AppImage.
- [x] `desktop/README.md`: `cargo run` på macOS använder riktiga ljudenheter och din riktiga profilmapp, och kör migreringen. Hänvisa till testerna och `cargo run --example screenshots` för arbete utan riktig enhet.

**Status: implementerat.** README säger också att ljudeffekten i andra appar ska stängas av före hörseltestet. Inte gjort: rapporten vill ha samma upplysning i testets introduktion, och `docs/manual-test.md` beskriver fortfarande delad profillista och varning för SoundSource.

---

## Kontroll före släpp

- [ ] `make test` på macOS och `cargo test` på Linux.
- [ ] `AUDIOCURVE_HW_TESTS=1` på macOS med AirPods, och på Linux (container eller maskin, se etapp 3).
- [ ] Lyssna på AirPods: utgångsbyte åt båda håll, start av hörseltestet medan musik nyss pausats, tystning mitt i en ton.
- [ ] AU:n i en extern värd: spara, stäng och öppna en session, och kör automation av Output level.
- [x] Skriv **Status: implementerat** med avvikelser under varje uppgift, som i planen från den 28 november.
