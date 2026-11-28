# Designplan för nivåskydd, latens och stereobehandling i AudioCurve

**Status** · Beslutsunderlag från kodgranskningen den 28 november 2026, kompletterat samma dag efter en andra granskning med provkörningar av kärnan. Åtgärderna nedan är förslag. Acceptanskriterierna avser framtida verifiering.

**Föreslagen ordning.** Avsnitt 2 först, eftersom det inträffar vid varje växling av Bypass eller utgång i desktopappen. Därefter avsnitt 1, 3, 4, 5 och 6. Avsnitt 7 och 8 kräver beslut om avsedd användning och kan påbörjas parallellt.

## 1. Behåll nivåskyddet vid ogiltiga parametrar

**Prioritet hög.** DSP-kärnan publicerar inkommande parameterblock direkt. När `limiter_enabled` är NaN blir jämförelsen med 0,5 falsk. Både bandens nivåbegränsning och slutlimitern kopplas då ur. En signal kan därmed passera över det senast inställda taket. Provkörning med taket −20 dBFS och en sinus på −0,9 dBFS gav −5,2 dBFS ut. [Parametermottagning och limiterbeslut](../../../dsp/src/kernel.rs)

Ett ogiltigt tak ger också fel nivå. `f64::min` returnerar det andra argumentet när ett av dem är NaN, så NaN eller +∞ i `mpo_dbfs` gör att limitern använder sitt absoluta tak på −1 dBFS i stället för det senast giltiga. Provkörningen gav −2,3 dBFS ut där −20 dBFS gällde före det ogiltiga blocket. [Limiterns tak](../../../dsp/src/limiter.rs)

Risken i drift är i dag låg. `fitting::params` ersätter NaN och begränsar tak, nivåer och förstärkningar, AU:ns parametrar har fasta intervall och limiterflaggan skapas från en bool. Felet når kärnan bara via en bugg i en anropare eller en ny anropare av C-gränssnittet. Prioriteten gäller därför kärnans säkerhetskontrakt, inte ett observerat fel. [Parameterbygget](../../../core/src/fitting.rs)

**Föreslagen design.** Validera varje parameterblock före publicering. Behåll hela den senast godkända inställningen om ett säkerhetskritiskt värde är ogiltigt. Vid första start används kärnans dokumenterade standardvärden. Tillämpa samma kontrakt på inställningar som sparas för återanvändning vid byte av samplingsfrekvens. Bevara dokumenterade specialfall, exempelvis att NaN i den manuella talvikten väljer talprofilen. [C-gränssnittet](../../../Packages/AudioCurveCore/Sources/CAudioCurveDSP/include/audiocurve_dsp.h)

**Acceptanskriterium.** Ställ taket på −20 dBFS, mata båda kanalerna över taket och skicka ett ogiltigt block i taget. Prova NaN i limiterflaggan, NaN, +∞ och −∞ i taket, oändlig in- och utnivå och kompressionsförhållandet noll. Varje körning ska ge samma utsignal som en referenskörning med den senast giltiga inställningen, även efter att ljudmotorn återskapats.

**Status: implementerat.**

- `Params::is_valid` godkänner ett block när varje värde är ändligt och varje kompressionsförhållande är större än noll. Undantaget är NaN i `speech_weight`, som enligt dokumentationen väljer talprofilen.
- `Handle::set_params` publicerar bara giltiga block och returnerar om blocket togs emot. Ett ogiltigt block ignoreras helt. Före första giltiga block gäller standardvärdena.
- Desktopappens `Engine` sparar bara block som kärnan tagit emot. En ny motor vid byte av samplingsfrekvens får därför den senast giltiga inställningen.
- C-gränssnittet är oförändrat. Huvudfilen dokumenterar nu regeln.
- Värden utanför de dokumenterade intervallen men ändliga godtas. Limitern begränsar ändå taket till högst −1 dBFS, och anroparna klämmer intervallen i `fitting::params` och AU:ns parametrar.
- Tester: `an_invalid_block_keeps_the_last_valid_settings` med 15 ogiltiga block, `an_invalid_first_block_keeps_the_defaults` och `a_documented_nan_speech_weight_is_still_valid` ([kernel.rs](../../../dsp/tests/kernel.rs)) samt `a_new_sample_rate_carries_the_last_valid_params` ([fake_platform.rs](../../../desktop/tests/fake_platform.rs)). Utsignalen jämförs sampel för sampel med en referenskörning.

## 2. Fastställ när utgångstaket ska gälla

**Prioritet hög.** Vid växling mellan aktiv och inaktiv behandling blandar kärnan in den fördröjda, obehandlade signalen efter limitern under 50 ms. En insignal över taket kan därför ge en utsignal över taket redan under övergången. Provkörning med taket −20 dBFS gav −8,3 dBFS under de första 30 ms efter avstängning. I desktopappen sker detta vid varje växling av Bypass och vid byte till en utgång som inte är vald för behandling. I helt inaktivt läge är genomsläpp av originalsignalen avsiktligt. [Övertoning och signalordning](../../../dsp/src/kernel.rs)

Audio Unit släpper dessutom igenom värdens signal utan tak när kärnan ännu inte är skapad, när värdens inhämtning returnerar fel och när färre än två buffertar levereras. [Audio Units renderkod](../../../AU/AudioCurveAudioUnit.swift)

**Beslut före implementation.** Ange för varje driftläge om användaren ska kunna lita på det inställda taket. Det gäller aktiv behandling, båda övertoningsriktningarna, inaktiv utgång, värdens bypass, uttryckligen avstängd limiter och AU:ns genomsläpp innan kärnan finns. Om ett läge ska ge transparent genomsläpp måste användaren kunna se när nivåskyddet upphör. Om taket ska gälla under en övertoning behöver skyddet omfatta den färdiga mixen.

**Acceptanskriterium.** Växla i båda riktningarna under ihållande ton och korta transienter över taket. Mät båda kanalerna från samplen före växlingen till efter avslutad övertoning. I skyddade lägen ska både sampeltoppar och toppar mellan sampel klara den beslutade digitala gränsen enligt en dokumenterad mätmetod. I lägen med transparent genomsläpp ska utsignalen efter övertoningen överensstämma med den tidsjusterade insignalen.

**Beslut 28 november 2026.**

| Driftläge | Tak |
|---|---|
| Aktiv behandling | Gäller |
| Övertoning till aktivt och till inaktivt | Gäller för den färdiga mixen |
| Helt inaktivt (Bypass, utgång som inte valts) | Släpps. Limitern släpper mjukt till transparent genomsläpp med klämning vid 0 dBFS |
| Uttryckligen avstängd limiter | Gäller inte. Klämning vid 0 dBFS |
| AU utan kärna eller med fel från värdens inhämtning | Tystnad |
| Värdens bypass i AU | Som helt inaktivt, med samma skyddade övertoning (avsnitt 3) |

Desktopappen visar redan när Bypass är på och vilka utgångar som behandlas. Det räcker som besked om att nivåskyddet är släppt.

**Status: implementerat.**

- Övertoningen sker nu före limitern. Originalsignalen fördröjs bara med bandens framförhållning, så den totala latensen är oförändrad.
- Limitern bär klämnivån genom fördröjningen tillsammans med samplet. Ett ändrat tak börjar därför gälla med framförhållningen, och de sampel som redan är på väg klipps inte hårt. Det gäller även när användaren sänker taket under aktiv behandling, där den gamla koden hårdklämde 184 sampel i provet.
- Limiterns förstärkning räknas i f64. I f32 stannade releasen ungefär 2·10⁻⁴ under ett, så en släppt limiter blev aldrig helt transparent.
- AU:n nollar utbuffertarna när kärnan saknas, när värdens inhämtning returnerar fel eller när färre än två buffertar levereras.
- Tester: `ceiling_holds_through_the_fade_to_inactive`, `ceiling_holds_through_the_fade_to_active` ([kernel.rs](../../../dsp/tests/kernel.rs)) och `lowered_ceiling_does_not_hard_clip_samples_in_flight` ([limiter.rs](../../../dsp/tests/limiter.rs)). Det som återstår att mäta är toppar mellan sampel under övertoningen och korta transienter. AU:ns felväg saknar automatiskt test.

## 3. Bevara Audio Units tidsläge vid bypass

**Prioritet medel.** Vid 48 kHz rapporterar Audio Unit 400 sampels DSP-latens, cirka 8,33 ms. Värdens bypass skickar ljudet direkt vidare. Vid återgång nollställs kärnans tillstånd. Skillnaden kan ge en hörbar tidsförskjutning eller fasfel vid parallell mixning. Styrtråden skriver dessutom till samma bypassflagga som ljudtråden läser utan synkronisering. [Audio Units renderkod](../../../AU/AudioCurveAudioUnit.swift) · [Latenstest](../../../dsp/tests/ffi.rs)

Latenskompensation räcker inte för ett ljudlöst byte. Filterbanken är ett LR4-träd med allpasskompensering. Den summerar till platt amplitud men har frekvensberoende gruppfördröjning, som inte ingår i den rapporterade latensen. Behandlad signal och tidsjusterad originalsignal tar därför inte ut varandra, inte ens vid styrka 0. En övertoning mellan dem ger kortvarig kamfiltrering. Detsamma gäller kärnans egen övertoning i avsnitt 2. [Filterbanken](../../../dsp/src/filterbank.rs)

**Föreslagen design.** Låt ljudtråden läsa bypassbegäran atomärt och sköta övergången mellan behandlad signal och latenskompenserad originalsignal. Utgå från kärnans faktiska latens vid aktuell samplingsfrekvens. Välj mellan att låta originalsignalen passera samma allpassfilter som filterbanken och att acceptera kamfiltreringen under övertoningen. Samordna valet av nivåskydd med beslutet i avsnitt 2.

**Acceptanskriterium.** Verifiera bypass med en impuls i varje kanal vid 44,1, 48 och 96 kHz. Impulsen ska komma ut efter exakt rapporterat antal sampel. Växla upprepade gånger under en kontinuerlig signal och kontrollera att varken ett tidshopp eller ett tomt ljudblock uppstår. Mät amplitudfelet under övertoningen med rosa brus och dokumentera det mot det valda alternativet. Kontrollera att ljudtråden kan läsa bypassbegäran utan lås eller allokering.

**Status: implementerat.**

- Kärnan har en atomär bypassflagga, `Handle::set_bypass` och `ac_kernel_set_bypass`. Medan den är på behandlas blocket som `active = 0`. Bypass använder därmed samma övertoning och latenskompensation som i avsnitt 2, och taket gäller under övertoningen.
- AU:n skriver värdens bypass till en `Atomic<Bool>` och lämnar den till kärnan en gång per renderanrop. Kärnan fortsätter att köra i bypass, så tillståndet nollställs inte längre vid återgång och tidsläget ändras inte.
- Har AU:n ingen kärna i bypass släpps värdens signal igenom oförändrad. Rapporterad latens är då 0.
- Kamfiltreringen under övertoningen accepteras. Originalsignalen går inte genom filterbankens allpassfilter.
- Tester: `bypass_impulse_arrives_after_the_reported_latency` vid 44,1, 48 och 96 kHz med exakt sampeljämförelse, och `bypass_toggles_glide_without_gaps_or_jumps` ([kernel.rs](../../../dsp/tests/kernel.rs)). AU:ns renderväg och amplitudfelet under övertoningen med rosa brus saknar automatiskt test.

## 4. Gör autoläget oberoende av stereopolaritet och värdens blockstorlek

**Prioritet medel.** Klassificeraren summerar vänster och höger kanal före effektberäkningen. Två lika starka signaler med motsatt polaritet tar då ut varandra och registreras som tystnad. Provkörning med talliknande pulser gav talvikten 0,91 med samma polaritet och 0,50, oförändrat startvärde, med omvänd höger kanal. Kärnan använder dessutom klassificeringen från slutet av ett ljudblock för att bearbeta hela blocket. Det gör att tidpunkten för en ändrad förstärkning kan bero på värdens buffertstorlek. [Klassificeraren](../../../dsp/src/classifier.rs) · [Tillämpning av talvikt](../../../dsp/src/kernel.rs)

**Föreslagen design.** Beräkna medeleffekten över de två kanalerna. Låt ett nytt klassificeringsbeslut påverka ljudet från nästa interna analysram, med ramgränser som följer signalens tidslinje.

**Acceptanskriterier.**

- Kör samma tal- och musikexempel med normal och omvänd polaritet i höger kanal. Klassificerarens talvikt ska följa samma förlopp i båda körningarna.
- Rendera samma stereosignal med skilda tal- och musikprofiler, först med fasta block och sedan med växlande och udda blockstorlekar. Jämför utsignalerna sampel för sampel, även där klassificeringen växlar.

**Status: implementerat.**

- Klassificeraren räknar medeleffekten av de två kanalerna, `(L² + R²)/2`, i stället för effekten av deras summa. Med två identiska kanaler blir värdet detsamma som förut.
- Kärnan delar varje block vid klassificerarens ramgränser (10 ms). Varje del bearbetas med talvikten från de ramar som avslutats före den, och därefter klassificeras delen. Ett nytt beslut påverkar därför ljudet från nästa ram.
- Prestandatestet är oförändrat: 1,11 s mot 1,12 s före ändringen.
- Tester: `inverted_polarity_in_one_channel_classifies_the_same` ([classifier.rs](../../../dsp/tests/classifier.rs)) kräver identisk talvikt efter varje block. `auto_mode_output_does_not_depend_on_the_block_size` ([kernel.rs](../../../dsp/tests/kernel.rs)) renderar musik följt av tal i autoläge med block om 512, 480 och växlande storlekar (37, 511, 1, 1000, 129, 64) och kräver sampelidentisk utsignal. Före ändringen skilde sig utsignalen från sampel 239 920. Tal- och musiksignalerna ligger nu i de delade testhjälparna.

## 5. Undvik subnormala tal i ljudtråden

**Prioritet medel inför porten till Linux och Windows.** Ingen del av kedjan hanterar subnormala tal. Vid digital tystnad klingar biquadfiltrens tillstånd (f32) och kompressorernas effektmedelvärde (f64) av mot subnormala värden. Apple Silicon räknar med dem utan märkbar kostnad. På x86 kan varje operation bli mångfalt långsammare, vilket med 12 kompressorer och 99 filtersektioner per öra kan ge ljudavbrott i början av en paus. [Biquad](../../../dsp/src/biquad.rs) · [Kompressorn](../../../dsp/src/compressor.rs)

**Föreslagen design.** Sätt FTZ och DAZ i början av varje anrop till `process` på x86 och återställ det tidigare läget efteråt, eftersom värdens tråd delas med andra insticksprogram. Komplettera med att nollställa filter- och detektortillstånd under en tröskel, så att beteendet inte beror på värdens flyttalsläge.

**Acceptanskriterium.** Mät tid per block på x86 under 10 s digital tystnad efter en ton på −6 dBFS. Ingen blocktid efter tonen får överstiga den största blocktiden under tonen med mer än en dokumenterad marginal. Utsignalen under tystnaden ska vara exakt noll.

**Status: implementerat.**

- Ny modul [denormal.rs](../../../dsp/src/denormal.rs). Varje rekursivt tillstånd nollas när beloppet understiger 10⁻³⁰, cirka −600 dB. Det gäller biquadfiltrens tillstånd, kompressorns effektmedelvärde, bandbudgetens dämpning och mätarnas effektmedelvärde.
- Biquadfiltrets två tillståndsvariabler nollas tillsammans. Om de nollas var för sig sätter den ena igång den andra igen, och filterbanken fastnar då i en gränscykel strax över tröskeln.
- På x86-64 sätter `FtzGuard` FTZ och DAZ under varje anrop till `Handle::process` och återställer värdens läge efteråt.
- Före ändringen gav en ton följd av tystnad 46 500 subnormala sampel i utsignalen. Kompressorns effektvärde, bandbudgetens dämpning och mätarnas effektvärde passerade också det subnormala intervallet. Nu är utsignalen exakt noll och inget tillstånd blir subnormalt.
- Tester: ett enhetstest per tillstånd i `biquad.rs`, `compressor.rs`, `meters.rs` och `kernel.rs`, `silence_after_a_tone_never_outputs_subnormal_samples` ([kernel.rs](../../../dsp/tests/kernel.rs)) och `guard_sets_and_restores_ftz_daz`, som bara körs på x86-64.
- Hela DSP-sviten, även `guard_sets_and_restores_ftz_daz`, passerar som `x86_64-apple-darwin` under Rosetta 2. Tidsmätningen per block återstår på riktig x86-hårdvara, eftersom tider under Rosetta inte är representativa.

## 6. Dokumentera nivåbegränsning per öra

**Prioritet låg.** Bandbudget och slutlimiter arbetar oberoende per kanal. Det är avsiktligt för hörselkompensation, där taket gäller per öra och ett öra inte ska dämpas av det andra. I professionell ljudproduktion flyttar oberoende begränsning stereobilden när bara den ena kanalen når taket. [Bandbudgeten](../../../dsp/src/kernel.rs) · [Limitern](../../../dsp/src/limiter.rs)

**Föreslagen design.** Beskriv beteendet i AU:ns dokumentation och i README. Om professionell användning blir ett krav, besluta om en valfri kopplad limiter. Bandbudgeten ska fortsatt arbeta per öra.

**Acceptanskriterium.** Dokumentationen anger att taket gäller per kanal och att stereobilden kan påverkas när en kanal begränsas.

**Status: implementerat.** README beskriver under *Hearing safety* att taket gäller per öra och att stereobilden kan förskjutas när en sida begränsas. Där står också i vilka driftlägen taket gäller enligt beslutet i avsnitt 2. Kommentaren till `mpo_dbfs` i C-gränssnittet säger detsamma. En kopplad limiter för professionell användning är inte införd. Den kräver ett beslut om produktkraven i avsnitt 8.

## 7. Utöka testerna till fler samplingsfrekvenser

**Prioritet medel.** Kärnans tester och mätningar körs bara vid 48 kHz. Den lägsta delningsfrekvensen ligger vid cirka 177 Hz. Vid 96 och 192 kHz ligger den mycket lågt i förhållande till samplingsfrekvensen, där biquadfilter i transponerad direktform med f32-tillstånd ger mer kvantiseringsbrus. Vid 44,1 kHz och lägre slås band ovanför 0,45 · fs ihop. Inget av detta är mätt. [Kärnans tester](../../../dsp/tests/kernel.rs) · [Mätprogrammet](../../../dsp/examples/measure.rs)

`cargo test --release` kompilerar inte, eftersom `assert_no_alloc` tar bort `AllocDisabler` i releasebyggen. Mätningar som kräver releaseprestanda kan därför inte köras som tester.

**Föreslagen design.** Parametrisera nivåskydds-, latens- och distorsionstesterna över 44,1, 48, 96 och 192 kHz. Låt allokeringskontrollen vara villkorad på samma sätt som `assert_no_alloc`, så att testsviten kompilerar i båda byggprofilerna.

**Acceptanskriterium.** Testsviten kompilerar och passerar med och utan `--release`. Mätrapporten visar THD+N, brusgolv, toppar mellan sampel och latens för varje samplingsfrekvens, med absoluta gränser enligt avsnitt 8.

**Status: implementerat, utom mätrapporten per samplingsfrekvens.**

- `assert_no_alloc` används utan standardfunktionen `disable_release`. `cargo test --release` kompilerar och passerar, och allokeringskontrollen körs även i release.
- Nya [sample_rates.rs](../../../dsp/tests/sample_rates.rs) kör vid 44,1, 48, 96 och 192 kHz. Testerna kontrollerar taket för sampeltoppar och toppar mellan sampel, latens och bypassfördröjning, taket under båda övertoningarna, övertoningens exakta längd och THD+N.
- **Fynd: brus som växte med samplingsfrekvensen.** Med f32-tillstånd i biquadfiltren var THD+N för en ton på −20 dBFS vid 100 Hz −101 dB vid 48 kHz, −90 dB vid 96 kHz och −80 dB vid 192 kHz. Med f64-tillstånd ligger värdet kring −142 dB vid alla frekvenser. Testet har en preliminär gräns på −110 dB i väntan på avsnitt 8. Prestandatestet tar 1,19 s mot 1,11 s.
- **Fynd: övertoningen hade inte exakt längd.** Ett f32-steg per sampel summerade avrundningsfel. Vid 96 kHz blev övertoningen för lång och vid 192 kHz cirka 48 sampel för kort. Nu räknar en heltalsräknare exakt 50 ms vid alla frekvenser.
- Mätrapporten är omgenererad vid 48 kHz. Alla rader uppfylls och inget mätetal blev sämre. THD+N vid 250 Hz gick från ungefär −104 dB till mätgolvet −120 dB.
- Mätrapporten innehåller fortfarande bara 48 kHz. Att utöka den till fler samplingsfrekvenser kräver de absoluta gränserna i avsnitt 8.

## 8. Verifiera prestandan för den avsedda utrustningen

**Hörapparater.** DSP-taket anges i dBFS. För att bedöma högsta ljudtryck vid örat måste den avsedda kombinationen av utgång, volyminställning och hörtelefon vara känd. Projektet beskriver hörseltestet som okalibrerat. Specificera hårdvarukombination och akustiska acceptansgränser före mätning. Dokumentera sedan bland annat maximal akustisk utnivå och förstärkning med kopplare eller öronsimulator enligt tillämplig metod. [Projektets produktbeskrivning](../../../README.md) · [IEC 60118-0:2022](https://webstore.iec.ch/en/publication/62974)

Besluta också om AU:n ska användas med mikrofonsignal i realtid. Kärnans 8,33 ms plus värdens in- och utbuffertar överstiger då vanligen cirka 10 ms, där fördröjt och direkt ljud i öppna hörlurar ger hörbar kamfiltrering. För uppspelning från program spelar fördröjningen ingen roll, eftersom värden kompenserar för rapporterad latens.

**Professionell ljudutrustning.** Projektets mätrapport jämför bland annat distorsion, intermodulation och toppar mellan sampel mellan två programversioner. För en produktbedömning behöver varje mätetal också en absolut acceptansgräns, ett driftläge och reproducerbara provvillkor. Specificera dessa för den avsedda användningen. Mät total latens genom värd och ljudgränssnitt separat från kärnans rapporterade fördröjning. [Befintlig mätrapport](../../../dsp/measurements/report.md) · [AES17-2020](https://aes.org/publications/standards-store/?id=21)

**Underlag för beslut.** Granskningen fastställer kodens signalordning och identifierar ovanstående risker. Limiterns tak med 4x-interpolerad toppdetektering och hård begränsning håller i aktivt läge, icke-ändliga insignaler rensas på två ställen och ljudtråden allokerar inte. En bedömning av kravuppfyllelse återstår tills produktkraven är beslutade och mätresultaten kan knytas till en viss programversion, konfiguration och hårdvara.
