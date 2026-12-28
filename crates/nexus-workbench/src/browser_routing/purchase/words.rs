//! The words on a control or a page that matter to a purchase, in the languages of [`LANGUAGES`]. The lists hold what
//! shops write on their buttons. They need not be complete: a button they do not explain asks the person when it can
//! pay (`purchase.rs`).
//!
//! Text and lists are compared without case or accents ([`folded`]). A phrase matches consecutive whole words. A
//! phrase of [`JOINED`] matches anywhere, for the scripts that put no space between words or join a prefix to one.

use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization;

/// The languages the lists cover, by the first part of a page's `lang`.
const LANGUAGES: &[&str] = &[
    "en", "es", "ca", "pt", "fr", "it", "ro", "de", "nl", "sv", "da", "no", "nb", "nn", "fi", "pl", "cs", "sk", "hu",
    "bg", "hr", "sr", "bs", "sl", "el", "tr", "ru", "uk", "ar", "he", "iw", "fa", "hi", "id", "ms", "vi", "th", "zh",
    "ja", "ko",
];

/// Words that pay. No word beside them makes the control safe: "Pay for your cart" pays.
static PAY: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "pay, submit payment, confirm payment, complete payment, confirm and pay",
        // Spanish, Catalan, Portuguese, French, Italian, Romanian.
        "pagar, paga, pague, pagar ahora, confirmar pago, realizar pago, confirmar pagamento, pagament",
        "payer, payez, je paie, regler, valider le paiement, confirmer le paiement",
        "pagare, conferma pagamento, plateste, platiti, confirma plata",
        // German, Dutch, Swedish, Danish, Norwegian, Finnish.
        "bezahlen, zahlen, jetzt zahlen, zahlungspflichtig, kostenpflichtig, zahlung bestatigen",
        "betalen, betaal, betala, betal, maksa, maksaa, vahvista maksu",
        // Polish, Czech, Slovak, Hungarian, Croatian, Serbian, Slovenian, Bulgarian.
        "zapłać, zapłac, płacę, zapłacę, opłać, zaplatit, zaplatiť, zaplať, fizetés, fizetek, fizess, kifizetem",
        "plati, platite, plačaj, plačilo, плати, платете, платите, плащане",
        // Greek, Turkish, Russian, Ukrainian.
        "πληρωμή, πληρώστε, πλήρωσε, öde, ödeme yap, ödemeyi tamamla, ödemeyi onayla",
        "оплатить, оплата, оплатите, заплатить, сплатити, оплатити, сплатить",
        // Indonesian, Malay, Vietnamese.
        "bayar, bayar sekarang, thanh toán",
    ])
});

/// The same for the scripts of [`JOINED`].
static PAY_JOINED: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "支付, 付款, 买单, 買單, 支払, 決済, 결제, 지불, ชำระเงิน, จ่ายเงิน, भुगतान",
        "ادفع, الدفع, سداد, پرداخت, תשלום, שלם, שלמו",
    ])
});

/// Words that buy, unless the control names a cart: "Buy: add to basket" fills the basket.
static BUY: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "buy, purchase, subscribe, place order, place my order, place your order, submit order, confirm order",
        "confirm purchase, complete order, complete purchase, complete my order, complete your order, order now",
        "start subscription, donate, upgrade now, upgrade to, upgrade plan, renew now, renew subscription, top up",
        "add funds, book now, reserve now, place bid",
        // Spanish, Catalan, Portuguese.
        "comprar, compra, compre, comprar ahora, finalizar compra, realizar pedido, hacer pedido, confirmar pedido",
        "finalizar pedido, tramitar pedido, enviar pedido, suscribirse, suscribirme, suscribete, donar, subscriure",
        "fazer pedido, encomendar, concluir pedido, concluir compra, assinar, assine, doar",
        // French, Italian, Romanian.
        "acheter, achetez, commander, commandez, passer la commande, passer commande, valider la commande",
        "valider ma commande, confirmer la commande, s abonner, je m abonne, abonnez, faire un don",
        "acquista, acquistare, compra ora, ordina, completa l ordine, completa ordine, conferma ordine",
        "conferma l ordine, invia ordine, effettua ordine, abbonati, dona ora",
        "cumpara, comanda, trimite comanda, finalizeaza comanda, aboneaza, aboneaza te",
        // German, Dutch, Swedish, Danish, Norwegian, Finnish.
        "kaufen, kauf, sofortkauf, bestellen, bestellung aufgeben, bestellung abschicken, bestellung abschließen",
        "abonnieren, buchen, spenden, kopen, koop, koop nu, bestel, bestelling plaatsen, abonneren, doneren",
        "köp, köpa, slutför köp, beställ, beställa, lägg beställning, prenumerera",
        "køb, gennemfør køb, bestil, afgiv ordre, abonner, kjøp, fullfør kjøp, bestill, legg inn bestilling",
        "osta, ostaa, tilaa, tilaa nyt, vahvista tilaus, lähetä tilaus",
        // Polish, Czech, Slovak, Hungarian.
        "kup, kupuję, kupuj, zamawiam, zamów, złóż zamówienie, subskrybuj, koupit, kupit, objednat, objednávám",
        "odeslat objednávku, předplatit, kúpiť, objednať, objednávam, odoslať objednávku",
        "vásárlás, vásárolok, megveszem, megvásárolom, megrendelés, megrendelem, rendelés, előfizetés, előfizetek",
        // Croatian, Serbian, Slovenian, Bulgarian.
        "kupi, kupite, kupuj, naruči, naručite, naroči, oddaj naročilo, pretplati se, купи, купете, наручи",
        "купите, поръчай, завърши поръчката, изпрати поръчката, абонирай се",
        // Greek, Turkish.
        "αγορά, αγοράστε, αγόρασε, αγόρασέ το, παραγγελία, παραγγείλετε, ολοκλήρωση παραγγελίας, συνδρομή",
        "satın al, hemen al, sipariş ver, siparişi ver, siparişi onayla, siparişi tamamla, abone ol, bağış yap",
        // Russian, Ukrainian.
        "купить, купить сейчас, заказать, оформить заказ, подтвердить заказ, подписаться, оформить подписку",
        "купити, придбати, замовити, оформити замовлення, підтвердити замовлення, передплатити",
        // Indonesian, Malay, Vietnamese.
        "beli, beli sekarang, buat pesanan, pesan sekarang, langganan, berlangganan, langgan, buat pesanan sekarang",
        "mua, mua ngay, đặt hàng, đặt mua, đăng ký mua",
    ])
});

static BUY_JOINED: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "购买, 購買, 下单, 下單, 提交订单, 提交訂單, 确认订单, 確認訂單, 抢购, 搶購, 立即订购, 立即訂購, 订阅, 訂閱",
        "購入, 注文, 買う, 申し込, 申込, 定期購読, 課金, 구매, 구입, 주문, 구독",
        "ซื้อ, สมัครสมาชิก, खरीद, ऑर्डर करें, सदस्यता लें",
        "اشتر, شراء, اطلب الآن, تأكيد الطلب, إتمام الطلب, اشترك, خرید, ثبت سفارش",
        "קנה, קנו, קני, רכישה, רכוש, רכשו, הזמן עכשיו, בצע הזמנה, שלח הזמנה",
    ])
});

/// Words that name a cart or a list to buy from later, or a record of what was bought.
static CART: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "cart, basket, bag, wishlist, carrito, cesta, cistella, carrinho, sacola, cesto, panier, carrello, in cos, cosul",
        "warenkorb, einkaufswagen, einkaufskorb, merkzettel, wunschliste, winkelwagen, winkelmand, winkelmandje",
        "varukorg, varukorgen, kundvagn, kundvagnen, kurv, kurven, indkøbskurv, handlekurv, handlekurven, handlevogn",
        "ostoskori, ostoskoriin, koriin, koszyk, koszyka, košík, košíku, košíka, kosár, kosárba, košarica, košaricu",
        "košarico, korpa, korpu, количка, количката, корпа, корпу, καλάθι, sepet, sepete, корзина, корзину",
        "кошик, кошика, keranjang, troli, giỏ hàng, سلة, السلة, للسلة, عربة, العربة, سبد, סל, לסל, עגלה, לעגלה",
    ])
});

static CART_JOINED: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&["购物车, 購物車, 购物袋, 購物袋, カート, 買い物かご, 장바구니, ตะกร้า, รถเข็น, कार्ट"])
});

/// Words in a page's address or title that say it takes payment.
static CHECKOUT: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "checkout, check out, payment, payments, billing, pay",
        "pago, pagos, pagar, tramitar pedido, finalizar compra, finalizar pedido, pagamento, pagament",
        "caisse, paiement, cassa, plata, finalizare comanda, kasse, zahlung, bezahlen, zur kasse",
        "kassa, betaling, betalen, afrekenen, betalning, betala, maksu, płatność, platnosci, kasa, zamówienie",
        "pokladna, platba, platební, pénztár, fizetés, plaćanje, placanje, plačilo, blagajna, плащане, плаћање",
        "ταμείο, πληρωμή, ödeme, оплата, оформление заказа, оформлення замовлення, pembayaran, thanh toán",
    ])
});

static CHECKOUT_JOINED: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "结账, 結帳, 结算, 結算, 支付, 付款, 收银台, 購入手続, 注文確認, 支払, 決済, 결제, 주문서, ชำระเงิน, भुगतान",
        "الدفع, پرداخت, תשלום, קופה",
    ])
});

/// First words of a control that leaves, looks at something or takes something away. "Add", "Change" and "Apply" are
/// not here: "Add seat" and "Change plan" can pay.
static HARMLESS: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "edit, back, go back, cancel, close, remove, delete, show, hide, view, see, details, search, menu, help, copy",
        "print, share, save for later, previous, increase, decrease, log in, sign in, sign out",
        "editar, volver, cancelar, cerrar, eliminar, quitar, buscar, ver, ayuda, voltar, fechar, remover, ajuda",
        "modifier, retour, annuler, fermer, supprimer, rechercher, voir, aide",
        "bearbeiten, zurück, abbrechen, schließen, entfernen, löschen, suchen, hilfe",
        "modifica, indietro, annulla, chiudi, rimuovi, cerca, aiuto",
        "wijzigen, terug, annuleren, sluiten, verwijderen, zoeken",
    ])
});

/// The whole text of a control that agrees to what stands beside it. Beside a price, that can be a payment.
static AGREE: LazyLock<Phrases> = LazyLock::new(|| {
    Phrases::new(&[
        "confirm, continue, ok, okay, yes, submit, accept, agree, i agree, proceed, finish, complete, send",
        "confirmar, continuar, aceptar, aceitar, si, sim, enviar, confirmer, continuer, valider, accepter, oui, envoyer",
        "conferma, continua, accetta, invia, confirma, da, bestätigen, weiter, akzeptieren, absenden, ja",
        "bevestigen, doorgaan, verder, akkoord, bekräfta, fortsätt, bekræft, fortsæt, bekreft, fortsett, vahvista, jatka",
        "potwierdź, dalej, tak, potvrdit, potvrdiť, potvrdi, pokračovat, pokračovať, megerősítés, tovább, igen",
        "onayla, devam, devam et, tamam, evet, επιβεβαίωση, συνέχεια, ναι, потвърди, продължи, потврди",
        "подтвердить, продолжить, да, підтвердити, продовжити, так, konfirmasi, lanjutkan, sahkan, xác nhận, tiếp tục",
        "确认, 確認, 确定, 確定, 继续, 繼續, 同意, 続ける, 次へ, はい, 확인, 계속, 동의, ยืนยัน, ตกลง, पुष्टि करें, जारी रखें",
        "تأكيد, متابعة, موافق, نعم, تایید, ادامه, אישור, המשך, כן",
    ])
});

/// Signs that shops use alone on a button that pays nothing: quantities, arrows, close and menu.
const HARMLESS_SIGNS: &str = "+-−–×✕✖✗‹›«»<>←→↑↓▲▼…⋮⋯☰";

struct Phrases(Vec<Vec<String>>);

impl Phrases {
    /// Each line holds phrases separated by commas.
    fn new(lines: &[&str]) -> Phrases {
        Phrases(
            lines
                .iter()
                .flat_map(|line| line.split(','))
                .map(|phrase| split(&folded(phrase)))
                .filter(|phrase| !phrase.is_empty())
                .collect(),
        )
    }

    fn within(&self, words: &[String]) -> bool {
        self.0
            .iter()
            .any(|phrase| words.windows(phrase.len()).any(|run| run == phrase.as_slice()))
    }

    fn are(&self, words: &[String]) -> bool {
        self.0.iter().any(|phrase| phrase == words)
    }

    fn start(&self, words: &[String]) -> bool {
        self.0.iter().any(|phrase| words.starts_with(phrase))
    }

    /// Whether `text`, with no spaces left, holds a phrase.
    fn inside(&self, text: &str) -> bool {
        self.0.iter().any(|phrase| text.contains(&phrase.concat()))
    }
}

/// The words of a text, ready to compare.
pub(super) struct Words {
    words: Vec<String>,
    joined: String,
    /// Every sign in the text is one of [`HARMLESS_SIGNS`], and there is at least one.
    signs: bool,
}

impl Words {
    pub(super) fn of(text: &str) -> Words {
        let words = split(&folded(text));
        let mut signs = text.chars().filter(|char| !char.is_whitespace()).peekable();
        Words {
            joined: words.concat(),
            signs: signs.peek().is_some() && signs.all(|char| HARMLESS_SIGNS.contains(char)),
            words,
        }
    }

    pub(super) fn any(&self) -> bool {
        !self.words.is_empty()
    }

    pub(super) fn pay(&self) -> bool {
        PAY.within(&self.words) || PAY_JOINED.inside(&self.joined)
    }

    pub(super) fn buy(&self) -> bool {
        BUY.within(&self.words) || BUY_JOINED.inside(&self.joined)
    }

    pub(super) fn name_a_cart(&self) -> bool {
        CART.within(&self.words) || CART_JOINED.inside(&self.joined)
    }

    pub(super) fn name_a_checkout(&self) -> bool {
        CHECKOUT.within(&self.words) || CHECKOUT_JOINED.inside(&self.joined)
    }

    /// Whether the words, or the sign, say that the control pays nothing.
    pub(super) fn are_harmless(&self) -> bool {
        self.signs || HARMLESS.start(&self.words)
    }

    /// Whether the words only agree to something that stands beside the control.
    pub(super) fn agree(&self) -> bool {
        AGREE.are(&self.words)
    }
}

/// Whether the lists cover the language of a control: `lang` is the language the page states. A page that states none,
/// or states English over words with other letters, is not covered.
pub(super) fn covers(lang: &str, shown: &str) -> bool {
    let first = lang.split(['-', '_']).next().unwrap_or_default().trim().to_lowercase();
    let foreign = shown.chars().any(|char| char.is_alphabetic() && !char.is_ascii());
    LANGUAGES.contains(&first.as_str()) && !(first == "en" && foreign)
}

/// `text` in lower case, without accents, and without the invisible characters a page can put inside a word.
fn folded(text: &str) -> String {
    text.to_lowercase()
        .nfkd()
        .filter(|char| !matches!(char, '\u{300}'..='\u{36F}' | '\u{AD}' | '\u{200B}'..='\u{200F}' | '\u{2060}' | '\u{FEFF}'))
        .map(|char| match char {
            'ı' => 'i',
            'ς' => 'σ',
            other => other,
        })
        .collect()
}

/// The words of a folded text, split at anything not a letter or digit. A control's text is written for people, so a
/// brand like "PayPal" stays one word.
fn split(text: &str) -> Vec<String> {
    text.split(|char: char| !char.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}
