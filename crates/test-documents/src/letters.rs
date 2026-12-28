//! Letters of an invented household, for tests that learn from them.
//!
//! Each sender has a letterhead, a footer and a way to write. Senders of one trade use the
//! same words, so they are easy to confuse. Some senders write often and most of them
//! rarely. The text can have the errors of a bad text recognition.

/// The language of an archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    German,
    English,
    French,
}

/// One letter as an archive has it: its text and what a person has assigned.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Letter {
    pub correspondent: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub tags: Vec<String>,
    pub text: String,
}

impl Letter {
    /// A small WebP preview of the beginning of the letter for document lists.
    pub fn thumbnail(&self) -> Vec<u8> {
        use crate::sheet::{A4, Sheet, Typeface, wrap};
        let mut sheet = Sheet::blank(A4);
        let lines = self
            .text
            .lines()
            .flat_map(|line| wrap(line, Typeface::Sans, 14.0, A4.0 - 80.0));
        for (number, line) in lines.take(38).enumerate() {
            sheet.add(
                Typeface::Sans,
                14.0,
                40.0,
                52.0 + number as f32 * 20.0,
                &line,
            );
        }
        crate::images::webp(&crate::raster::Picture::of(&sheet, 30))
    }
}

/// What the letters of an archive have in common.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Archive {
    pub language: Language,
    pub senders: usize,
    /// How many of 1,000 characters are wrong.
    pub errors: usize,
    pub seed: u64,
}

struct Trade {
    names: [&'static str; 3],
    tag: &'static str,
    /// Sentences about the matter itself.
    about: [&'static str; 8],
}

struct Words {
    kinds: [Kind; 5],
    trades: [Trade; 8],
    /// How a letter begins and ends, in several ways.
    greetings: [&'static str; 3],
    goodbyes: [&'static str; 3],
    /// What stands above and below the text of every letter. `$` is a place for a value.
    head: [&'static str; 3],
    foot: [&'static str; 3],
    conditions: [&'static str; 8],
    to_pay: &'static str,
    important: &'static str,
    streets: [&'static str; 4],
    towns: [&'static str; 6],
    months: [&'static str; 12],
}

struct Kind {
    name: &'static str,
    subjects: [&'static str; 2],
    sentences: [&'static str; 6],
}

const GERMAN: Words = Words {
    kinds: [
        Kind {
            name: "Rechnung",
            subjects: ["Rechnung Nr. $n", "Ihre Rechnung $n vom $d"],
            sentences: [
                "Für unsere Leistungen berechnen wir Ihnen $a EUR.",
                "Bitte überweisen Sie den Betrag bis zum $d ohne Abzug.",
                "Im Gesamtbetrag sind 19 % Mehrwertsteuer enthalten, das sind $a EUR.",
                "Wir buchen den Betrag von Ihrem Konto ab, Mandat $n.",
                "Nettobetrag $a EUR, zuzüglich Mehrwertsteuer $a EUR.",
                "Bitte geben Sie bei der Zahlung die Rechnungsnummer $n an.",
            ],
        },
        Kind {
            name: "Mahnung",
            subjects: ["Zahlungserinnerung zu Rechnung $n", "Mahnung vom $d"],
            sentences: [
                "Leider konnten wir noch keinen Eingang Ihrer Zahlung feststellen.",
                "Der offene Betrag von $a EUR war am $d fällig.",
                "Wir berechnen eine Mahngebühr von $a EUR.",
                "Sollten Sie inzwischen gezahlt haben, betrachten Sie dieses Schreiben als gegenstandslos.",
                "Ohne Zahlung bis zum $d müssen wir weitere Schritte einleiten.",
                "Gerne vereinbaren wir mit Ihnen eine Zahlung in Raten.",
            ],
        },
        Kind {
            name: "Vertrag",
            subjects: ["Ihr Vertrag $n", "Vertragsunterlagen zu $n"],
            sentences: [
                "Vielen Dank, dass Sie sich für uns entschieden haben.",
                "Der Vertrag beginnt am $d und läuft vierundzwanzig Monate.",
                "Sie können mit einer Frist von drei Monaten zum Ende der Laufzeit kündigen.",
                "Bitte senden Sie uns ein unterschriebenes Exemplar zurück.",
                "Sie können den Vertrag innerhalb von vierzehn Tagen widerrufen.",
                "Die vereinbarten Bedingungen finden Sie in der Anlage.",
            ],
        },
        Kind {
            name: "Mitteilung",
            subjects: ["Information für unsere Kunden", "Änderung zum $d"],
            sentences: [
                "Wir möchten Sie über eine Änderung informieren.",
                "Ab dem $d gelten neue Preise und Bedingungen.",
                "Sie müssen nichts weiter tun.",
                "Auf den folgenden Seiten finden Sie alle Einzelheiten.",
                "Unsere neuen Öffnungszeiten finden Sie auf der Rückseite.",
                "Bitte bewahren Sie dieses Schreiben bei Ihren Unterlagen auf.",
            ],
        },
        Kind {
            name: "Angebot",
            subjects: ["Angebot $n", "Unser Angebot vom $d"],
            sentences: [
                "Gerne unterbreiten wir Ihnen folgendes Angebot.",
                "Der Gesamtpreis beträgt $a EUR inklusive Mehrwertsteuer.",
                "An dieses Angebot halten wir uns bis zum $d gebunden.",
                "Wir würden uns freuen, Ihren Auftrag zu erhalten.",
                "Bei Rückfragen stehen wir Ihnen gerne zur Verfügung.",
                "Die Ausführung ist etwa vier Wochen nach Ihrer Zusage möglich.",
            ],
        },
    ],
    trades: [
        Trade {
            names: ["Stadtwerke $", "$ Energie GmbH", "$strom AG"],
            tag: "Wohnung",
            about: [
                "Zählernummer $n, Zählerstand $n am $d.",
                "Ihr Stromverbrauch beträgt $n Kilowattstunden im Jahr.",
                "Der Arbeitspreis liegt bei 31,2 Cent je Kilowattstunde.",
                "Ihr neuer Abschlag für Strom und Gas beträgt $a EUR im Monat.",
                "Der Grundpreis für die Verbrauchsstelle beträgt $a EUR.",
                "Bitte lesen Sie Ihren Zähler bis zum $d ab.",
                "Verbrauchsstelle ist Ihre Wohnung im zweiten Obergeschoss.",
                "Der Anteil erneuerbarer Energien liegt bei 62 Prozent.",
            ],
        },
        Trade {
            names: ["$ Telekommunikation GmbH", "$net AG", "$ Mobil"],
            tag: "Telefon",
            about: [
                "Ihre Rufnummer ist $n, Ihre Kundennummer $n.",
                "Der Tarif enthält eine Flatrate für Telefon und Internet.",
                "Verbindungen im Zeitraum bis $d, siehe Einzelverbindungsnachweis.",
                "Der Router wird Ihnen am $d zugestellt.",
                "Ihr Datenvolumen beträgt 20 Gigabyte im Monat.",
                "Der Techniker schaltet den Anschluss am $d frei.",
                "Monatlicher Grundpreis für den Anschluss $a EUR.",
                "Gespräche ins Ausland kosten $a EUR.",
            ],
        },
        Trade {
            names: [
                "$ Versicherung AG",
                "$er Versicherungsverein",
                "$ Direkt Versicherungen",
            ],
            tag: "Versicherung",
            about: [
                "Ihre Versicherungsscheinnummer lautet $n.",
                "Der Beitrag für die Haftpflichtversicherung beträgt $a EUR im Jahr.",
                "Die Versicherungssumme beträgt fünf Millionen Euro.",
                "Bitte melden Sie einen Schaden unverzüglich unter der Schadennummer $n.",
                "Versichert sind Sie und die Mitglieder Ihres Haushalts.",
                "Die Selbstbeteiligung je Schadenfall beträgt $a EUR.",
                "Der Versicherungsschutz besteht seit dem $d.",
                "Ihre Schadenfreiheitsklasse hat sich geändert.",
            ],
        },
        Trade {
            names: ["Sparkasse $", "$er Bank eG", "Bankhaus $"],
            tag: "Bank",
            about: [
                "Kontoauszug Nr. $n, neuer Kontostand $a EUR.",
                "Der Zinssatz für Ihr Tagesgeldkonto beträgt 1,25 Prozent.",
                "Ihre neue Girokarte ist unterwegs, die Geheimzahl folgt getrennt.",
                "Der Freistellungsauftrag gilt bis zu einem Betrag von $a EUR.",
                "Ihr Depot hat zum $d einen Wert von $a EUR.",
                "Die Rate für Ihr Darlehen $n beträgt $a EUR.",
                "Wertstellung $d, Verwendungszweck $n.",
                "Bitte prüfen Sie die Buchungen auf Ihrem Konto.",
            ],
        },
        Trade {
            names: ["Praxis Dr. $", "Zahnarztpraxis $", "Labor $"],
            tag: "Gesundheit",
            about: [
                "Für die ärztliche Behandlung vom $d.",
                "Diagnose und Leistungen nach der Gebührenordnung, Ziffer $n.",
                "Ihr nächster Termin ist am $d um zehn Uhr.",
                "Die Laborwerte liegen im normalen Bereich.",
                "Bitte reichen Sie die Rechnung bei Ihrer Krankenkasse ein.",
                "Der Patient wurde über die Behandlung aufgeklärt.",
                "Prophylaxe und Zahnreinigung, Faktor 2,3.",
                "Wir haben Ihnen ein Rezept ausgestellt.",
            ],
        },
        Trade {
            names: ["Autohaus $", "Werkstatt $", "$ Kfz-Service"],
            tag: "Auto",
            about: [
                "Fahrzeug mit dem Kennzeichen, Fahrgestellnummer $n.",
                "Inspektion mit Ölwechsel und neuem Filter, $a EUR.",
                "Kilometerstand bei Annahme $n.",
                "Die Hauptuntersuchung ist am $d fällig.",
                "Zwei Reifen erneuert und ausgewuchtet.",
                "Bremsbeläge vorne ersetzt, Arbeitszeit zwei Stunden.",
                "Ihr Ersatzwagen steht am $d bereit.",
                "Bitte bringen Sie den Fahrzeugschein mit.",
            ],
        },
        Trade {
            names: ["Finanzamt $", "Stadt $ - Bürgeramt", "Gemeindekasse $"],
            tag: "Behörde",
            about: [
                "Aktenzeichen $n, Steuernummer $n.",
                "Gegen diesen Bescheid können Sie innerhalb eines Monats Einspruch einlegen.",
                "Die Festsetzung beruht auf den Angaben in Ihrer Erklärung.",
                "Grundsteuer für das Jahr, Hebesatz 480 Prozent.",
                "Die Müllgebühren betragen $a EUR im Jahr.",
                "Bitte reichen Sie die fehlenden Belege bis zum $d nach.",
                "Die Anmeldung Ihres Wohnsitzes ist am $d erfolgt.",
                "Es ergibt sich eine Erstattung von $a EUR.",
            ],
        },
        Trade {
            names: ["Malerbetrieb $", "$ Sanitär und Heizung", "Schreinerei $"],
            tag: "Haus",
            about: [
                "Arbeiten an der Heizung in Ihrem Haus am $d.",
                "Material und Anfahrt $a EUR, Arbeitslohn $a EUR.",
                "Zwei Wände gestrichen, Fläche 38 Quadratmeter.",
                "Der Wasserhahn in der Küche wurde ersetzt.",
                "Der Monteur war vier Stunden vor Ort.",
                "Einbau einer neuen Tür mit Rahmen aus Eiche.",
                "Wartung der Therme mit Messung der Abgase.",
                "Der Lohnanteil ist nach dem Gesetz steuerlich absetzbar.",
            ],
        },
    ],
    greetings: [
        "Sehr geehrte Frau Ahrend,",
        "Sehr geehrter Herr Ahrend,",
        "Guten Tag,",
    ],
    goodbyes: [
        "Mit freundlichen Grüßen",
        "Freundliche Grüße",
        "Mit besten Grüßen\nIhr Kundenservice",
    ],
    head: [
        "Telefon $n",
        "Ihr Zeichen $n, unser Zeichen $n",
        "Datum: $d",
    ],
    foot: ["IBAN DE$n $n", "Amtsgericht, HRB $n", "USt-IdNr. DE$n"],
    conditions: [
        "Es gelten unsere allgemeinen Geschäftsbedingungen in der jeweils gültigen Fassung.",
        "Änderungen bedürfen der Schriftform.",
        "Die Haftung für leichte Fahrlässigkeit ist ausgeschlossen, soweit das Gesetz es erlaubt.",
        "Gerichtsstand ist der Sitz des Unternehmens.",
        "Ihre Daten verarbeiten wir nach den Vorschriften zum Datenschutz.",
        "Ist eine Bestimmung unwirksam, so bleiben die übrigen Bestimmungen gültig.",
        "Eine Aufrechnung ist nur mit unbestrittenen Forderungen möglich.",
        "Der Kunde teilt eine neue Anschrift unverzüglich mit.",
    ],
    to_pay: "Zu bezahlen",
    important: "Wichtig",
    streets: ["Lindenweg", "Hafenstraße", "Am Mühlbach", "Schillerplatz"],
    towns: [
        "Norderau",
        "Wiesental",
        "Bad Hollen",
        "Kirchwerder",
        "Steinfurtbach",
        "Ostermoor",
    ],
    months: [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ],
};

const ENGLISH: Words = Words {
    kinds: [
        Kind {
            name: "Invoice",
            subjects: ["Invoice no. $n", "Your bill $n of $d"],
            sentences: [
                "The total for our services is $a USD.",
                "Please pay the amount by $d.",
                "This includes sales tax of $a USD.",
                "We will charge the amount to your card, reference $n.",
                "Subtotal $a USD, tax $a USD.",
                "Please quote the invoice number $n with your payment.",
            ],
        },
        Kind {
            name: "Reminder",
            subjects: ["Payment reminder for invoice $n", "Overdue account, $d"],
            sentences: [
                "We have not received your payment yet.",
                "The balance of $a USD was due on $d.",
                "A late fee of $a USD has been added.",
                "If you have paid in the meantime, please ignore this letter.",
                "Without a payment by $d we will have to take further steps.",
                "Please call us if you want to pay in installments.",
            ],
        },
        Kind {
            name: "Contract",
            subjects: ["Your contract $n", "Agreement $n"],
            sentences: [
                "Thank you for choosing us.",
                "The agreement starts on $d and runs for two years.",
                "You can cancel with a notice of three months before the end of the term.",
                "Please return one signed copy to us.",
                "You can withdraw from this agreement within fourteen days.",
                "The terms are in the attached pages.",
            ],
        },
        Kind {
            name: "Notice",
            subjects: ["Information for our customers", "Changes from $d"],
            sentences: [
                "We would like to inform you about a change.",
                "New prices and terms apply from $d.",
                "You do not need to do anything.",
                "You find all details on the next pages.",
                "Our new opening hours are on the back of this letter.",
                "Please keep this letter with your records.",
            ],
        },
        Kind {
            name: "Offer",
            subjects: ["Quotation $n", "Our offer of $d"],
            sentences: [
                "We are pleased to offer you the following.",
                "The total price is $a USD including tax.",
                "This quotation is valid until $d.",
                "We look forward to your order.",
                "Please contact us if you have any questions.",
                "We can begin about four weeks after your approval.",
            ],
        },
    ],
    trades: [
        Trade {
            names: ["$ Power & Light", "$ Energy Inc.", "City of $ Utilities"],
            tag: "Apartment",
            about: [
                "Meter number $n, reading $n on $d.",
                "Your electricity use is $n kilowatt hours this year.",
                "The rate is 14.2 cents for each kilowatt hour.",
                "Your new monthly payment for electricity and gas is $a USD.",
                "The basic charge for the service address is $a USD.",
                "Please read your meter by $d.",
                "The service address is your apartment on the second floor.",
                "The share of renewable energy is 62 percent.",
            ],
        },
        Trade {
            names: ["$ Telecom", "$net Inc.", "$ Mobile"],
            tag: "Phone",
            about: [
                "Your phone number is $n, your account number $n.",
                "The plan has unlimited calls and internet.",
                "Calls until $d, see the itemized list.",
                "The router will be delivered on $d.",
                "Your data allowance is 20 gigabytes a month.",
                "The technician will activate the line on $d.",
                "Monthly charge for the line $a USD.",
                "International calls cost $a USD.",
            ],
        },
        Trade {
            names: ["$ Insurance Company", "$ Mutual", "$ Direct Insurance"],
            tag: "Insurance",
            about: [
                "Your policy number is $n.",
                "The premium for liability coverage is $a USD a year.",
                "The coverage limit is five million dollars.",
                "Please report a claim at once with the claim number $n.",
                "You and the members of your household are insured.",
                "The deductible for each claim is $a USD.",
                "The coverage has been in force since $d.",
                "Your no-claims discount has changed.",
            ],
        },
        Trade {
            names: ["Bank of $", "$ Savings Bank", "$ Credit Union"],
            tag: "Bank",
            about: [
                "Statement no. $n, new balance $a USD.",
                "The interest rate for your savings account is 1.25 percent.",
                "Your new debit card is on its way, the PIN follows separately.",
                "The tax form for your interest shows $a USD.",
                "Your investments are worth $a USD as of $d.",
                "The payment for your loan $n is $a USD.",
                "Posted on $d, reference $n.",
                "Please check the transactions on your account.",
            ],
        },
        Trade {
            names: ["Dr. $ Family Practice", "$ Dental Care", "$ Laboratory"],
            tag: "Health",
            about: [
                "For the medical treatment on $d.",
                "Diagnosis and services, code $n.",
                "Your next appointment is on $d at ten o'clock.",
                "The laboratory results are in the normal range.",
                "Please submit the bill to your health plan.",
                "The patient was informed about the treatment.",
                "Dental cleaning and examination, two X-rays.",
                "We have written a prescription for you.",
            ],
        },
        Trade {
            names: ["$ Motors", "$ Auto Repair", "$ Car Service"],
            tag: "Car",
            about: [
                "Vehicle identification number $n.",
                "Inspection with oil change and new filter, $a USD.",
                "Mileage at check-in $n.",
                "The next state inspection is due on $d.",
                "Two tires replaced and balanced.",
                "Front brake pads replaced, two hours of labor.",
                "Your rental car is ready on $d.",
                "Please bring the vehicle registration.",
            ],
        },
        Trade {
            names: ["$ Tax Office", "Town of $ Clerk", "$ County Treasurer"],
            tag: "Government",
            about: [
                "File number $n, taxpayer number $n.",
                "You can appeal this decision within thirty days.",
                "The assessment is based on the statements in your return.",
                "Property tax for the year, rate 1.48 percent.",
                "The fee for waste collection is $a USD a year.",
                "Please send the missing receipts by $d.",
                "Your change of address was recorded on $d.",
                "You will get a refund of $a USD.",
            ],
        },
        Trade {
            names: ["$ Painting", "$ Plumbing and Heating", "$ Carpentry"],
            tag: "House",
            about: [
                "Work on the heating in your house on $d.",
                "Material and travel $a USD, labor $a USD.",
                "Two walls painted, area 410 square feet.",
                "The faucet in the kitchen was replaced.",
                "The technician was on site for four hours.",
                "Installation of a new door with an oak frame.",
                "Maintenance of the furnace with a test of the exhaust.",
                "Please keep this paper for your home warranty.",
            ],
        },
    ],
    greetings: ["Dear Ms. Ahrend,", "Dear Mr. Ahrend,", "Hello,"],
    goodbyes: [
        "Sincerely",
        "Best regards",
        "Kind regards\nYour customer service",
    ],
    head: [
        "Phone $n",
        "Your reference $n, our reference $n",
        "Date: $d",
    ],
    foot: [
        "Account $n, routing number $n",
        "Registered company no. $n",
        "Tax ID $n",
    ],
    conditions: [
        "Our general terms and conditions apply in their current version.",
        "Changes must be made in writing.",
        "Liability for slight negligence is excluded as far as the law permits.",
        "The place of jurisdiction is the seat of the company.",
        "We process your data under the rules on data protection.",
        "If one provision is invalid, the other provisions remain in force.",
        "Claims can be offset only if they are not in dispute.",
        "The customer reports a new address without delay.",
    ],
    to_pay: "To pay",
    important: "Important",
    streets: [
        "Linden Avenue",
        "Harbor Street",
        "Mill Creek Road",
        "Schiller Square",
    ],
    towns: [
        "North Ellery",
        "Willowdale",
        "Port Hollen",
        "Kirkwater",
        "Stonebrook",
        "Eastmoor",
    ],
    months: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
};

const FRENCH: Words = Words {
    kinds: [
        Kind {
            name: "Facture",
            subjects: ["Facture n° $n", "Votre facture $n du $d"],
            sentences: [
                "Le montant de nos prestations s'élève à $a EUR.",
                "Merci de régler cette somme avant le $d.",
                "Ce montant comprend la TVA de 20 %, soit $a EUR.",
                "Nous prélèverons ce montant sur votre compte, mandat $n.",
                "Total hors taxes $a EUR, TVA $a EUR.",
                "Merci d'indiquer le numéro de facture $n lors du paiement.",
            ],
        },
        Kind {
            name: "Relance",
            subjects: ["Rappel de paiement, facture $n", "Relance du $d"],
            sentences: [
                "Sauf erreur de notre part, votre paiement ne nous est pas parvenu.",
                "La somme de $a EUR était due le $d.",
                "Des frais de retard de $a EUR ont été ajoutés.",
                "Si vous avez déjà payé, veuillez ne pas tenir compte de ce courrier.",
                "Sans paiement avant le $d, nous devrons engager d'autres démarches.",
                "Nous pouvons convenir ensemble d'un paiement échelonné.",
            ],
        },
        Kind {
            name: "Contrat",
            subjects: ["Votre contrat $n", "Documents du contrat $n"],
            sentences: [
                "Nous vous remercions de votre confiance.",
                "Le contrat commence le $d pour une durée de vingt-quatre mois.",
                "Vous pouvez résilier avec un préavis de trois mois avant l'échéance.",
                "Merci de nous retourner un exemplaire signé.",
                "Vous disposez d'un délai de quatorze jours pour vous rétracter.",
                "Les conditions convenues figurent en annexe.",
            ],
        },
        Kind {
            name: "Avis",
            subjects: ["Information à nos clients", "Changement à partir du $d"],
            sentences: [
                "Nous souhaitons vous informer d'un changement.",
                "De nouveaux tarifs s'appliquent à partir du $d.",
                "Vous n'avez aucune démarche à effectuer.",
                "Vous trouverez tous les détails dans les pages suivantes.",
                "Nos nouveaux horaires se trouvent au verso.",
                "Merci de conserver ce courrier avec vos documents.",
            ],
        },
        Kind {
            name: "Devis",
            subjects: ["Devis n° $n", "Notre offre du $d"],
            sentences: [
                "Nous avons le plaisir de vous proposer l'offre suivante.",
                "Le prix total est de $a EUR toutes taxes comprises.",
                "Cette offre est valable jusqu'au $d.",
                "Nous serions heureux de recevoir votre commande.",
                "Nous restons à votre disposition pour toute question.",
                "Les travaux peuvent commencer quatre semaines après votre accord.",
            ],
        },
    ],
    trades: [
        Trade {
            names: ["Régie d'électricité de $", "$ Énergie SA", "Électricité $"],
            tag: "Appartement",
            about: [
                "Compteur n° $n, relevé $n le $d.",
                "Votre consommation est de $n kilowattheures par an.",
                "Le prix est de 22,8 centimes par kilowattheure.",
                "Votre nouvelle mensualité pour l'électricité et le gaz est de $a EUR.",
                "L'abonnement pour le lieu de consommation coûte $a EUR.",
                "Merci de relever votre compteur avant le $d.",
                "Le lieu de consommation est votre appartement au deuxième étage.",
                "La part des énergies renouvelables est de 62 pour cent.",
            ],
        },
        Trade {
            names: ["$ Télécom", "$net SA", "$ Mobile"],
            tag: "Téléphone",
            about: [
                "Votre numéro de téléphone est le $n, votre numéro de client le $n.",
                "Le forfait comprend les appels illimités et internet.",
                "Appels jusqu'au $d, voir le relevé détaillé.",
                "La box vous sera livrée le $d.",
                "Votre volume de données est de 20 gigaoctets par mois.",
                "Le technicien activera la ligne le $d.",
                "Abonnement mensuel de la ligne $a EUR.",
                "Les appels vers l'étranger coûtent $a EUR.",
            ],
        },
        Trade {
            names: ["Assurances $", "Mutuelle de $", "$ Assurance Directe"],
            tag: "Assurance",
            about: [
                "Votre numéro de police est le $n.",
                "La cotisation pour la responsabilité civile est de $a EUR par an.",
                "Le plafond de garantie est de cinq millions d'euros.",
                "Merci de déclarer tout sinistre sans délai sous le numéro $n.",
                "Vous et les membres de votre foyer êtes assurés.",
                "La franchise par sinistre est de $a EUR.",
                "La garantie est en vigueur depuis le $d.",
                "Votre bonus a changé.",
            ],
        },
        Trade {
            names: ["Banque de $", "Caisse d'épargne $", "Crédit $"],
            tag: "Banque",
            about: [
                "Relevé de compte n° $n, nouveau solde $a EUR.",
                "Le taux de votre livret est de 1,25 pour cent.",
                "Votre nouvelle carte est en route, le code suit séparément.",
                "Le relevé fiscal de vos intérêts indique $a EUR.",
                "Votre portefeuille vaut $a EUR au $d.",
                "La mensualité de votre prêt $n est de $a EUR.",
                "Date de valeur $d, référence $n.",
                "Merci de vérifier les opérations de votre compte.",
            ],
        },
        Trade {
            names: ["Cabinet du Dr $", "Cabinet dentaire $", "Laboratoire $"],
            tag: "Santé",
            about: [
                "Pour les soins médicaux du $d.",
                "Diagnostic et actes selon la nomenclature, code $n.",
                "Votre prochain rendez-vous est le $d à dix heures.",
                "Les résultats d'analyse sont dans les valeurs normales.",
                "Merci d'envoyer la feuille de soins à votre caisse.",
                "Le patient a été informé du traitement.",
                "Détartrage et examen dentaire, deux radiographies.",
                "Nous vous avons établi une ordonnance.",
            ],
        },
        Trade {
            names: ["Garage $", "$ Automobiles", "Atelier $"],
            tag: "Voiture",
            about: [
                "Véhicule immatriculé, numéro de châssis $n.",
                "Révision avec vidange et filtre neuf, $a EUR.",
                "Kilométrage à la réception $n.",
                "Le contrôle technique est à faire avant le $d.",
                "Deux pneus remplacés et équilibrés.",
                "Plaquettes de frein avant remplacées, deux heures de travail.",
                "Votre véhicule de prêt est disponible le $d.",
                "Merci d'apporter la carte grise.",
            ],
        },
        Trade {
            names: ["Centre des impôts de $", "Mairie de $", "Trésorerie de $"],
            tag: "Administration",
            about: [
                "Dossier n° $n, numéro fiscal $n.",
                "Vous pouvez contester cette décision dans un délai de deux mois.",
                "Le calcul repose sur les éléments de votre déclaration.",
                "Taxe foncière de l'année, taux 48 pour cent.",
                "La redevance pour les ordures est de $a EUR par an.",
                "Merci d'envoyer les justificatifs manquants avant le $d.",
                "Votre changement d'adresse a été enregistré le $d.",
                "Vous recevrez un remboursement de $a EUR.",
            ],
        },
        Trade {
            names: ["$ Peinture", "Plomberie $", "Menuiserie $"],
            tag: "Maison",
            about: [
                "Travaux sur le chauffage de votre maison le $d.",
                "Fournitures et déplacement $a EUR, main-d'œuvre $a EUR.",
                "Deux murs peints, surface 38 mètres carrés.",
                "Le robinet de la cuisine a été remplacé.",
                "Le technicien est resté quatre heures sur place.",
                "Pose d'une porte neuve avec cadre en chêne.",
                "Entretien de la chaudière avec mesure des gaz.",
                "La main-d'œuvre ouvre droit à un crédit d'impôt.",
            ],
        },
    ],
    greetings: ["Madame,", "Monsieur,", "Bonjour,"],
    goodbyes: [
        "Veuillez agréer nos salutations distinguées",
        "Cordialement",
        "Bien à vous\nLe service clients",
    ],
    head: [
        "Téléphone $n",
        "Vos références $n, nos références $n",
        "Le $d",
    ],
    foot: ["IBAN FR$n $n", "RCS n° $n", "TVA intracommunautaire FR$n"],
    conditions: [
        "Nos conditions générales de vente s'appliquent dans leur version en vigueur.",
        "Toute modification doit être faite par écrit.",
        "La responsabilité pour faute légère est exclue dans les limites de la loi.",
        "Le tribunal compétent est celui du siège de l'entreprise.",
        "Nous traitons vos données selon les règles de protection des données.",
        "Si une clause est nulle, les autres clauses restent valables.",
        "La compensation n'est possible qu'avec des créances non contestées.",
        "Le client communique sans délai sa nouvelle adresse.",
    ],
    to_pay: "À payer",
    important: "Important",
    streets: [
        "rue des Tilleuls",
        "rue du Port",
        "chemin du Moulin",
        "place Voltaire",
    ],
    towns: [
        "Norvallon",
        "Boisclair",
        "Saint-Hollen",
        "Montrivière",
        "Pierrefont",
        "Estmarais",
    ],
    months: [
        "janvier",
        "février",
        "mars",
        "avril",
        "mai",
        "juin",
        "juillet",
        "août",
        "septembre",
        "octobre",
        "novembre",
        "décembre",
    ],
};

/// The same numbers on every computer.
struct Chance(u64);

impl Chance {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from((self.0 >> 11) % limit as u64).unwrap_or(0)
    }

    fn one<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }

    /// Some of these in a new order.
    fn some(&mut self, all: &[&'static str], count: usize) -> Vec<&'static str> {
        let mut all = all.to_vec();
        for place in (1..all.len()).rev() {
            all.swap(place, self.below(place + 1));
        }
        all.truncate(count);
        all
    }
}

struct Sender {
    name: String,
    trade: usize,
    address: String,
    /// The numbers in its footer never change.
    foot: String,
    phone: String,
    greeting: &'static str,
    goodbye: &'static str,
    /// The head is a picture, and no text recognition reads it.
    has_picture: bool,
    /// It uses only some of the sentences.
    about: Vec<&'static str>,
    sentences: Vec<Vec<&'static str>>,
}

/// Makes this many letters. The order is the one in which they came.
#[must_use]
pub fn letters(archive: Archive, count: usize) -> Vec<Letter> {
    let words = match archive.language {
        Language::German => &GERMAN,
        Language::English => &ENGLISH,
        Language::French => &FRENCH,
    };
    let mut chance = Chance(archive.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut senders: Vec<Sender> = Vec::new();
    while senders.len() < archive.senders {
        let sender = Sender::new(words, &mut chance);
        if senders.iter().all(|other| other.name != sender.name) {
            senders.push(sender);
        }
    }
    let letters = (0..count).map(|_| {
        // The first senders write most letters.
        let place = chance.below(1000) * chance.below(1000) / 1000;
        let sender = &senders[place * senders.len() / 1000];
        let mut letter = sender.write(words, &mut chance);
        letter.text = misread(&letter.text, archive.errors, &mut chance);
        letter
    });
    letters.collect()
}

impl Sender {
    fn new(words: &Words, chance: &mut Chance) -> Self {
        const PARTS: [&str; 24] = [
            "bel", "dor", "fal", "gar", "hal", "ist", "kor", "lan", "mar", "nor", "ost", "pel",
            "quin", "ros", "sal", "tor", "ulm", "var", "wes", "zel", "bri", "cas", "den", "eld",
        ];
        let trade = chance.below(words.trades.len());
        let mut name: String = (0..2 + chance.below(2))
            .map(|_| chance.one(&PARTS))
            .collect();
        name[..1].make_ascii_uppercase();
        let name = chance.one(&words.trades[trade].names).replace('$', &name);
        let number = 1 + chance.below(180);
        let zip = 10_000 + chance.below(89_999);
        let (street, town) = (chance.one(&words.streets), chance.one(&words.towns));
        let foot = words.foot.map(|line| fill(line, words, chance)).join(" | ");
        let kinds = words.kinds.iter();
        let sentences = kinds.map(|kind| chance.some(&kind.sentences, 3)).collect();
        Self {
            address: format!("{street} {number}, {zip} {town}"),
            foot,
            phone: fill(words.head[0], words, chance),
            greeting: chance.one(&words.greetings),
            goodbye: chance.one(&words.goodbyes),
            has_picture: chance.below(10) < 3,
            about: chance.some(&words.trades[trade].about, 5),
            sentences,
            name,
            trade,
        }
    }

    fn write(&self, words: &Words, chance: &mut Chance) -> Letter {
        // Invoices are the most frequent ones.
        let kind = chance.one(&[0, 0, 0, 0, 1, 2, 3, 3, 4]);
        let mut lines = Vec::new();
        if !self.has_picture {
            lines.extend([&self.name, &self.address, &self.phone].map(String::clone));
        }
        lines.push(String::new());
        lines.push("Kim Ahrend\nGartenweg 12\n24999 Norderau".into());
        lines.push(fill(words.head[1], words, chance));
        lines.push(fill(words.head[2], words, chance));
        lines.push(String::new());
        lines.push(fill(chance.one(&words.kinds[kind].subjects), words, chance));
        lines.push(self.greeting.into());
        let about = 2 + chance.below(3);
        let mut body = chance.some(&self.about, about);
        body.extend(chance.some(&self.sentences[kind], 2));
        let sentences = body.iter().map(|sentence| fill(sentence, words, chance));
        lines.push(sentences.collect::<Vec<_>>().join(" "));
        lines.push(String::new());
        lines.push(self.goodbye.into());
        lines.push(format!("{} | {} | {}", self.name, self.address, self.foot));
        // Some letters have pages of conditions behind them, and those of contracts most of
        // the time.
        if chance.below(10) < if kind == 2 { 7 } else { 1 } {
            for page in 2..4 + chance.below(3) {
                lines.push(format!("- {page} -"));
                for paragraph in 1..12 {
                    let condition = chance.some(&words.conditions, 3).join(" ");
                    lines.push(format!("{paragraph}. {condition}"));
                }
            }
        }
        let trade = &words.trades[self.trade];
        let mut tags = Vec::new();
        // People forget a tag now and then.
        if chance.below(100) < 92 {
            tags.push(trade.tag.to_owned());
        }
        if kind < 2 && chance.below(100) < 92 {
            tags.push(words.to_pay.to_owned());
        }
        if kind == 2 && chance.below(100) < 60 {
            tags.push(words.important.to_owned());
        }
        Letter {
            correspondent: self.name.clone(),
            kind: words.kinds[kind].name.to_owned(),
            tags,
            text: lines.join("\n"),
        }
    }
}

/// Puts values into the places of a sentence: `$n` is a number, `$a` an amount, `$d` a day.
fn fill(sentence: &str, words: &Words, chance: &mut Chance) -> String {
    let mut parts = sentence.split('$');
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let value = match part.chars().next() {
            Some('n') => format!("{}", 1000 + chance.below(9_000_000)),
            Some('a') => format!("{},{:02}", 5 + chance.below(900), chance.below(100)),
            _ => {
                let (day, year) = (1 + chance.below(28), 2019 + chance.below(7));
                match chance.below(2) {
                    0 => format!("{day:02}.{:02}.{year}", 1 + chance.below(12)),
                    _ => format!("{day} {} {year}", chance.one(&words.months)),
                }
            }
        };
        text.push_str(&value);
        text.push_str(part.get(1..).unwrap_or_default());
    }
    text
}

/// Makes the mistakes of a text recognition with a bad scan.
fn misread(text: &str, errors: usize, chance: &mut Chance) -> String {
    const SIMILAR: [(char, &str); 22] = [
        ('l', "1"),
        ('i', "l"),
        ('m', "rn"),
        ('n', "ri"),
        ('e', "c"),
        ('c', "e"),
        ('o', "0"),
        ('a', "o"),
        ('u', "ii"),
        ('ü', "u"),
        ('ö', "o"),
        ('ä', "a"),
        ('ß', "B"),
        ('é', "e"),
        ('è', "e"),
        ('S', "5"),
        ('B', "8"),
        ('t', "f"),
        ('h', "li"),
        ('g', "q"),
        ('0', "O"),
        ('1', "l"),
    ];
    let mut result = String::with_capacity(text.len());
    for character in text.chars() {
        if character == '\n' || chance.below(1000) >= errors {
            result.push(character);
            continue;
        }
        let similar = SIMILAR.iter().find(|(right, _)| *right == character);
        match (chance.below(5), similar) {
            // Something in the middle of a word looks like a space.
            (0, _) => {
                result.push(character);
                result.push(' ');
            }
            (1, _) => {}
            (_, Some((_, wrong))) => result.push_str(wrong),
            (_, None) => result.push(chance.one(&['.', ',', '\'', '|', 'i'])),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_is_always_the_same() {
        for language in [Language::German, Language::English, Language::French] {
            let archive = Archive {
                language,
                senders: 20,
                errors: 30,
                seed: 7,
            };
            let letters = super::letters(archive, 200);
            assert_eq!(letters, super::letters(archive, 200));
            assert_ne!(letters, super::letters(Archive { seed: 8, ..archive }, 200));
            let count = |wanted: fn(&Letter) -> &String| {
                let all: std::collections::BTreeSet<_> = letters.iter().map(wanted).collect();
                all.len()
            };
            assert!((10..=20).contains(&count(|letter| &letter.correspondent)));
            assert_eq!(count(|letter| &letter.kind), 5);
            assert!(letters.iter().all(|letter| !letter.text.contains('$')));
        }
    }
}
