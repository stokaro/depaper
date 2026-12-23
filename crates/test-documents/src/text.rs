//! Invented letters. Names, places, numbers and companies do not exist.

use serde::Serialize;

/// The language of a page, written as the code that Tesseract uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ara,
    Ces,
    #[serde(rename = "chi_sim")]
    ChiSim,
    Eng,
    Deu,
    Ell,
    Fra,
    Heb,
    Ita,
    Jpn,
    Kat,
    Pol,
    Spa,
    Rus,
}

pub(crate) struct Letter {
    pub sender: &'static str,
    pub subject: &'static str,
    pub paragraphs: &'static [&'static str],
}

pub(crate) fn letter(language: Language) -> &'static Letter {
    match language {
        Language::Ara
        | Language::Ces
        | Language::ChiSim
        | Language::Heb
        | Language::Jpn
        | Language::Kat => panic!("there is no letter in this language"),
        Language::Eng => &ENGLISH,
        Language::Deu => &GERMAN,
        Language::Ell => &GREEK,
        Language::Fra => &FRENCH,
        Language::Ita => &ITALIAN,
        Language::Pol => &POLISH,
        Language::Spa => &SPANISH,
        Language::Rus => &RUSSIAN,
    }
}

const ENGLISH: Letter = Letter {
    sender: "Marlowe Street Boiler Service",
    subject: "Yearly inspection of your heating, 14 March 2025",
    paragraphs: &[
        "Dear Ms Quillfeather, our engineer visited your house on 11 March 2025 and checked the boiler, \
         the pump and the six radiators on the ground floor. The flame is steady, the pressure stays at \
         1.6 bar and the chimney is free of soot.",
        "One valve in the kitchen no longer closes. We replaced its seal and filled the system with fresh \
         water. The old seal was twelve years old, which is a normal age for this part. Please look at the \
         pressure gauge once a month and call us if it falls below 1.0 bar.",
        "The visit took ninety minutes. We charge 84.50 for the work, 12.30 for the seal and 6.00 for the \
         journey, which makes 102.80 in total. Your customer number is 40713 and the number of this report \
         is 2025-0318. Nothing is due now, because the amount is part of your service contract.",
        "The next inspection is planned for March 2026. We will send you a postcard with three possible \
         dates in January. If you move before then, please tell us the new address, so that the guarantee \
         for the boiler stays valid. With kind regards, Orson Blythe, workshop manager.",
    ],
};

const GERMAN: Letter = Letter {
    sender: "Gärtnerei Lindenwirth",
    subject: "Ihre Bestellung vom 3. September 2024",
    paragraphs: &[
        "Sehr geehrter Herr Übelacker, vielen Dank für Ihre Bestellung. Wir haben die zwölf Rosenstöcke, \
         drei Säcke Blumenerde und die große Gießkanne für Sie zurückgelegt. Die Pflanzen stehen im \
         Gewächshaus und werden jeden Morgen gegossen.",
        "Am Donnerstag, dem 12. September 2024, liefern wir zwischen acht und zehn Uhr. Unser Fahrer hilft \
         Ihnen gern, die schweren Säcke bis zur Gartentür zu tragen. Bitte sorgen Sie dafür, dass die \
         Einfahrt frei ist, denn der Anhänger ist breiter als ein gewöhnliches Auto.",
        "Setzen Sie die Rosen möglichst noch vor dem ersten Frost in die Erde. Das Pflanzloch soll doppelt \
         so breit sein wie der Ballen. Drücken Sie die Erde fest an und gießen Sie jeden Stock mit etwa \
         zehn Litern Wasser. Im Frühjahr kürzen Sie die Triebe auf drei bis fünf Augen.",
        "Der Rechnungsbetrag von 187,40 Euro ist innerhalb von vierzehn Tagen fällig. Bei Überweisungen \
         nennen Sie bitte die Nummer 7728. Für Rückfragen erreichen Sie uns täglich außer sonntags. \
         Mit freundlichen Grüßen, Käthe Lindenwirth.",
    ],
};

const FRENCH: Letter = Letter {
    sender: "Bibliothèque du Vieux Moulin",
    subject: "Renouvellement de votre carte, le 22 janvier 2025",
    paragraphs: &[
        "Chère Madame Bellefontaine, votre carte de lecture arrive à échéance à la fin du mois de février. \
         Nous serions très heureux de vous garder parmi nos lecteurs. Le renouvellement est gratuit pour \
         les élèves et coûte quinze euros pour les adultes.",
        "Vous avez encore trois livres à la maison : un atlas des rivières, un roman policier et un \
         recueil de recettes. La date de retour est fixée au 8 février. Si vous n'avez pas terminé votre \
         lecture, téléphonez-nous et nous prolongerons le prêt de deux semaines.",
        "Depuis décembre, la salle du premier étage est ouverte le mercredi soir jusqu'à vingt heures. \
         Vous y trouverez des journaux, une grande table près de la fenêtre et du café. Un atelier de \
         reliure commence en avril, et les places sont limitées à huit personnes.",
        "Pour renouveler votre carte, présentez cette lettre à l'accueil avec une pièce d'identité. Votre \
         numéro de lectrice est le 5096. Nous vous prions d'agréer, chère Madame, nos salutations les \
         meilleures. Théophile Garance, responsable du prêt.",
    ],
};

const ITALIAN: Letter = Letter {
    sender: "Officina Biciclette Rondinella",
    subject: "Riparazione della sua bicicletta, 6 maggio 2025",
    paragraphs: &[
        "Gentile signor Cavalluccio, la sua bicicletta è pronta. Abbiamo cambiato la catena, regolato i \
         freni e sostituito la camera d'aria della ruota posteriore. Il telaio è in buone condizioni e \
         non presenta crepe.",
        "Le consigliamo di controllare la pressione delle gomme ogni due settimane. Con una pressione \
         troppo bassa la gomma si consuma più velocemente e pedalare diventa faticoso. L'officina è \
         aperta dal martedì al sabato, dalle nove alle diciotto.",
        "Il costo totale è di 63,20 euro, di cui 38,00 per il lavoro. La ricevuta porta il numero 1184. \
         Può pagare al momento del ritiro. Cordiali saluti, Ottavia Rondinella.",
    ],
};

const SPANISH: Letter = Letter {
    sender: "Escuela de Música La Golondrina",
    subject: "Matrícula para el curso de otoño, 30 de junio de 2025",
    paragraphs: &[
        "Estimado señor Peñaranda, hemos recibido la solicitud para su hija. La plaza en la clase de \
         violín está reservada y las lecciones empiezan el lunes 15 de septiembre a las cinco de la tarde. \
         Cada lección dura cuarenta y cinco minutos.",
        "La escuela presta un instrumento durante el primer año. Le pedimos que lo guarde en su estuche y \
         que no lo deje cerca de la calefacción. Si se rompe una cuerda, tráigalo a la secretaría y \
         nosotros la cambiaremos sin ningún coste.",
        "La cuota mensual es de 42,50 euros y se paga durante los primeros diez días de cada mes. El número \
         de matrícula es el 3365. Reciba un cordial saludo, Íñigo Valdeolmos, director.",
    ],
};

const RUSSIAN: Letter = Letter {
    sender: "Пекарня «Тёплый хлеб»",
    subject: "Заказ на 19 октября 2024 года",
    paragraphs: &[
        "Уважаемая Агафья Снегирёва, спасибо за ваш заказ. К субботе мы испечём два больших пирога с \
         яблоками, сорок булочек с маком и один каравай. Всё будет готово к девяти часам утра.",
        "Пожалуйста, возьмите с собой две корзины, потому что пироги ещё тёплые и их нельзя складывать \
         друг на друга. Дома накройте их чистым полотенцем и оставьте остывать на столе.",
        "Стоимость заказа составляет 1840 рублей. Номер вашей квитанции 627. Если планы изменятся, \
         позвоните нам до четверга. С уважением, Елисей Калачов.",
    ],
};

const POLISH: Letter = Letter {
    sender: "Zakład Szewski Żurawinka",
    subject: "Naprawa butów, zlecenie z 4 lutego 2025",
    paragraphs: &[
        "Szanowna Pani Gęślińska, pani buty są już gotowe. Wymieniliśmy obie podeszwy, zszyliśmy pękniętą \
         cholewkę i wyczyściliśmy skórę. Łączna kwota do zapłaty wynosi 146,50 złotych.",
        "Buty można odebrać od środy do piątku między dziewiątą a siedemnastą. Prosimy zabrać ze sobą \
         kwit z numerem 3381. Jeśli źle się czują państwo w drodze, możemy wysłać paczkę pocztą.",
        "Radzimy smarować skórę raz w miesiącu i suszyć buty z dala od ognia. Dziękujemy za zaufanie. \
         Z poważaniem, Świętosława Żołędziowa.",
    ],
};

const GREEK: Letter = Letter {
    sender: "Ξυλουργείο Η Καρυδιά",
    subject: "Παραγγελία για ένα τραπέζι, 7 Ιουλίου 2025",
    paragraphs: &[
        "Αγαπητή κυρία Θαλασσινού, το τραπέζι σας είναι έτοιμο. Το ξύλο είναι καρυδιά, έχει μήκος δύο \
         μέτρα και χωράει οκτώ καρέκλες. Βάλαμε και το μικρό συρτάρι που ζητήσατε.",
        "Θα το φέρουμε την Πέμπτη ανάμεσα στις εννέα και στις έντεκα το πρωί. Παρακαλούμε να είναι ανοιχτή \
         η πόρτα του κήπου, γιατί το τραπέζι δεν χωράει στη σκάλα.",
        "Το υπόλοιπο ποσό είναι 415 ευρώ. Ο αριθμός της παραγγελίας είναι 2094. Με εκτίμηση, Ψυχογιός \
         Φλωρινιώτης.",
    ],
};
