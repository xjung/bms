const RU = {
  title: "bms",
  "nav.ledger": "Операции",
  "nav.report": "Отчёт",
  "nav.rules": "Правила",
  "nav.categories": "Категории",
  "tool.data": "Данные",
  "tool.import": "Загрузить выписку",
  "tool.export": "Выгрузить в CSV",
  "nav.budget": "Бюджет",
  "nav.groups": "Группы",
  "groups.group": "Группа",
  "groups.categories": "Категории",
  "groups.allTaken": "все категории уже в группах",
  "groups.members": "Категории",
  "groups.save": "Добавить в группу",
  "groups.empty": "групп пока нет",
  "groups.count": "групп: {n}",
  "groups.renameTo": "Новое название группы:",
  "groups.pick": "Кафе, Рестораны…",
  "said.grouped": "категорий в группе «{group}»: +{n}",
  "said.noCategories": "выберите хотя бы одну категорию",
  "said.ungrouped": "«{name}» больше не в группе «{group}»",
  "said.renamedGroup": "группа переименована; перенесено планов: {budgets}",
  "budget.exclude": "Не учитывать",
  "budget.ungrouped": "Вне групп",
  "budget.ungroupedHint": "не входит ни в одну группу",
  "budget.noCurrency":
    "Сначала выберите основную валюту в настройках: бюджет планируется в одной валюте.",
  "budget.amount": "План",
  "budget.spent": "Факт",
  "budget.left": "Остаток",
  "budget.save": "Запланировать",
  "budget.copy": "Скопировать прошлый месяц",
  "budget.empty": "пока ничего не запланировано",
  "budget.overBy": "перерасход",
  "budget.leftOf": "остаток",
  "budget.ratesExact": "курсы на последний день месяца",
  "budget.ratesNear": "ближайшие загруженные курсы",
  "said.planned": "запланировано: {name}",
  "said.unplanned": "план для «{name}» удалён",
  "said.copied": "план прошлого месяца скопирован",
  "tool.add": "Добавить операцию",
  "tool.backup": "Копия базы",
  "tool.rates": "Загрузить курсы",
  "tool.settings": "Настройки",
  "settings.title": "Настройки",
  "settings.currency": "Основная валюта учёта",
  "settings.incomeGroups": "Группы доходов",
  "settings.budget": "Бюджет",
  "settings.incomeGroupsHint": "группы, которые считаются доходом для бюджета",
  "budget.income": "Ожидаемый доход",
  "budget.received": "Пришло",
  "budget.receivedHint": "через группы доходов",
  "budget.expect": "Запланировать",
  "profit.title": "Прибыль",
  "profit.noGroups":
    "Укажите в настройках группы, через которые приходят деньги, — тогда график сможет " +
    "отличить доход от расходов.",
  "profit.planned": "план",
  "profit.actual": "факт",
  "profit.plannedTotal": "Прибыль по плану",
  "profit.actualTotal": "Прибыль по факту",
  "profit.difference": "Разница план/факт",
  "profit.in": "пришло",
  "said.expected": "ожидаемый доход: {amount}",
  "said.expectedNone": "доход на этот месяц не запланирован",
  "settings.currencyHint":
    "в ней считаются приблизительный итог отчёта и вся страница «Бюджет», по загруженным " +
    "вами курсам; оставьте пустым, чтобы не было ни того, ни другого",
  "settings.sources": "Источники выписок",
  "settings.sourcesPlaceholder": "добавьте источник, например наличные",
  "settings.sourcesHint":
    "добавляются по одному; при загрузке выписки предлагаются только они как источник операций",
  "settings.save": "Сохранить",
  "rates.title": "Загрузить курсы валют",
  "rates.note":
    "Один запрос в неделю за выбранный период и ещё один на его последний день, с {site}. " +
    "С этого компьютера уходят только код валюты и дата.",
  "rates.currencies": "Валюты",
  "rates.currenciesHint": "не меньше двух; хранятся только курсы между ними",
  "rates.pick": "выберите хотя бы две",
  "rates.skipped": "дней, за которые у сайта ничего нет: {skipped}",
  "rates.held": "Сохранённые курсы",
  "rates.day": "Дата",
  "rates.currency": "Валюта",
  "rates.rate": "Курс",
  "rates.none": "за этот период ничего не хранится",
  any: "все",
  none: "ничего",
  expense: "расход",
  income: "приход",
  reset: "Сбросить",
  close: "Закрыть",
  forget: "Удалить",
  "filter.period": "Период",
  "period.all": "Весь срок",
  "period.since": "с {name}",
  "period.until": "по {name}",
  "period.thisMonth": "Этот месяц",
  "period.lastMonth": "Прошлый месяц",
  "period.last30": "Последние 30 дней",
  "period.thisYear": "Этот год",
  "filter.category": "Категория",
  "filter.group": "Группа",
  "filter.currency": "Валюта",
  "filter.bank": "Источник",
  "filter.direction": "Приход или расход",
  "filter.leaveOut": "Не показывать",
  "filter.excludeCategories": "Категории",
  "ledger.note": "Нажмите на категорию, чтобы изменить её.",
  "column.date": "Дата",
  "column.category": "Категория",
  "column.description": "Описание",
  "column.bank": "Источник",
  "column.amount": "Сумма",
  "column.original": "В валюте операции",
  "column.currency": "Валюта",
  "column.income": "Приход",
  "column.expense": "Расход",
  "column.net": "Разница",
  "column.count": "Операций",
  "column.share": "Доля расходов",
  "column.matches": "Как ищется",
  "column.transactions": "Операций",
  "column.labels": "Названий",
  "column.label": "Название от банка",
  "column.edit": "Правка",
  "column.alsoSpelled": "Другие написания",
  "dimension.category": "Категория",
  "dimension.group": "Группа",
  "dimension.month": "Месяц",
  "dimension.source": "Источник",
  remove: "убрать",
  edit: "исправить",
  "said.notOnTheList": "«{name}» нет в списке",
  "report.byCategory": "по категориям",
  "report.summary": "Сводка",
  "report.byGroup": "по группам",
  "report.byMonth": "по месяцам",
  "report.byBank": "по источникам",
  "report.noGroup": "вне групп",
  "report.converted": "Всё это в",
  "report.convertedNote":
    "Каждая строка выше, пересчитанная по загруженным вами курсам; валюты одной строки " +
    "сложены. Приблизительно — и это единственные цифры здесь, которых не называл ни один банк.",
  "report.in": "приход",
  "report.out": "расход",
  "report.rows": "операций",
  "report.totalIn": "Итог в {currency}",
  "report.missing": "нет курса для {currencies}",
  "report.approximateHint": "пересчитано по курсам с {site}",
  "rules.note": "Правило решает категорию для операций, о которых верно его условие, — и сейчас, и впредь.",
  "rules.conditions": "Условия",
  "rules.removeCondition": "убрать это условие",
  "rules.op.contains": "содержит",
  "rules.op.like": "подходит под шаблон",
  "rules.op.is": "равно",
  "rules.op.isNot": "не равно",
  "rules.op.in": "одно из",
  "rules.op.notIn": "не одно из",
  "rules.hint.contains": "слово, которое есть в этом поле",
  "rules.hint.like": "Яндекс Доставка.*",
  "rules.hint.text": "всё значение целиком",
  "rules.hint.list": "по одному значению в строке",
  "rules.editRaw": "править как предложение",
  "rules.buildRows": "собрать по условиям",
  "rules.incomplete": "завершите или уберите незаконченное условие",
  "rules.cannotParse": "это предложение не собирается из условий — правьте его как предложение",
  "rules.save": "Сохранить правило",
  "rules.test": "Предпросмотр",
  "rules.preview": "Что сделает это правило",
  "preview.now": "Сейчас",
  "preview.wouldBe": "Станет",
  "preview.count": "подходит: {n} · изменится: {moving}",
  "preview.kept":
    "Из них {n} останутся как есть: их решило более строгое правило, они уже в этой " +
    "категории или изменены вручную.",
  "preview.unchanged": "останется как есть",
  "preview.emptyCondition": "ни одна операция не подходит под это условие",
  "preview.more": "и ещё {n}",
  "said.nothingToTest": "сначала введите условие",
  "categories.from": "Категория или название от банка",
  "categories.to": "Новое название",
  "categories.rename": "Переименовать",
  "categories.waiting": "Ждут решения",
  "categories.waitingNote": "Нажмите на название, чтобы перенести его в поле выше.",
  "import.title": "Загрузка выписки",
  "import.note": "Один и тот же файл можно загружать сколько угодно раз: операции не задвоятся.",
  "import.files": "Файлы выписок (CSV)",
  "import.match": "Сопоставьте колонки файла",
  "import.field": "Поле",
  "import.value": "Значение",
  "import.constant": "Константа",
  "import.constantHint": "одна на все строки",
  "import.notMapped": "(не сопоставлено)",
  "import.notChosen": "(не выбран)",
  "import.pick": "выберите файлы выписок, чтобы увидеть их колонки",
  "import.required": "это поле должно быть заполнено",
  "import.reading": "Чтение…",
  "import.importing": "Загрузка…",
  "import.unreadable": "файлы, которые не удалось разобрать",
  "import.field.occurred_at": "дата и время",
  "import.field.booked_at": "дата проведения",
  "import.field.source": "источник",
  "import.field.account": "счёт",
  "import.field.card": "карта",
  "import.field.description": "описание",
  "import.field.operation_type": "тип операции",
  "import.field.category": "категория",
  "import.field.amount": "сумма",
  "import.field.currency": "валюта",
  "import.field.original_amount": "сумма в валюте операции",
  "import.field.original_currency": "валюта операции",
  "import.field.city": "город",
  "import.field.mcc": "МСС-код",
  "import.field.status": "статус",
  "entry.title": "Новая операция",
  "entry.date": "Дата",
  "entry.bank": "Источник",
  "entry.direction": "Приход или расход",
  "entry.amount": "Сумма",
  "entry.currency": "Валюта",
  "entry.save": "Добавить",
  "entry.delete": "Удалить",
  "entry.changeTitle": "Исправить операцию",
  "entry.changeNote": "Это ваша запись: её можно исправить целиком или удалить.",
  "entry.saveChange": "Сохранить",
  "entry.editTitle": "исправить или удалить эту строку",
  "entry.confirm": "Удалить «{name}» ({amount})? Вернуть не получится.",
  "said.changed": "исправлено: {name} ({amount})",
  "said.removedRow": "удалено: {name} ({amount})",
  "nav.about": "Справка",
  "faq.categories": "Категории, названия и группы",
  "faq.categoriesA":
    "Категория — ваше слово для вида трат: банк ставит на операцию своё название, а категория — " +
    "это то, чем вы решили это название считать. Если переименовать категорию, вместе с ней " +
    "переедут её операции, а если назвать её так же, как уже существующую, две сольются в одну. " +
    "Названия, о которых вы ещё ничего не решили, ждут решения: укажите, чем считать такое, — " +
    "ответ запомнится, и следующая выписка с ним приедет уже решённым.",
  "faq.categoriesB":
    "Группа — это несколько категорий, которые планируются вместе, и только на группу " +
    "страница «Бюджет» ставит план. Категория входит ровно в одну группу; переименование " +
    "группы в уже существующую сливает обе.",
  "faq.condition": "Условия",
  "faq.conditionA":
    "Всякое правило — условие: предложение, которое правило применяет ко всякой операции, о " +
    "которой оно верно. Один получатель — тоже предложение: description = \"POS MARKET 000123\". " +
    "А служба доставки, которая пишет каждый заказ по-своему и проводит заказ и чаевые под одним " +
    "именем, требует пошире: " +
    'description like "Яндекс Доставка.*" and amount > 200000 — это заказы, а ' +
    'description like "Яндекс Доставка.*" and amount in (5000, 10000, 20000) — чаевые.',
  "faq.conditionB":
    "В предложении есть поле, сравнение и значение; несколько таких можно соединить словами " +
    "and и or. Поля: description, amount, currency, bank, category, type, city, mcc и " +
    "direction. Сравнения: =, !=, <, <=, >, >=, like, in и not in; после «in» идёт список в " +
    "скобках, а «like» принимает шаблон — о нём чуть ниже.",
  "faq.pattern": "Как написать шаблон для «like»",
  "faq.patternA":
    "Шаблон описывает значение целиком, как = и in, а не его кусок. description like " +
    '"Яндекс Доставка" — это описание «Яндекс Доставка» и никакое другое; чтобы поймать ' +
    "слово где угодно, поставьте .* с обеих сторон: description like " +
    '".*Яндекс Доставка.*". Заглавные и строчные буквы ' +
    "не различаются в любом случае.",
  "faq.patternB":
    "Обратный слэш нужен перед символами . * + ? | ( ) [ ] { } ^ $ \\ — и перед \", иначе " +
    "она закончит шаблон. Поэтому для платежа, записанного как Такси* 4821, нужно " +
    'description like "Такси\\*.*": звёздочка здесь часть имени получателя, а не повтор.',
  "faq.patternC":
    "Шаблон, который не читается, отклоняется при сохранении правила — с указанием места, " +
    "на котором разбор остановился, так что правило никогда не сохранится, ловя не то, что " +
    "вы имели в виду.",
  "pattern.dot": "любой один символ",
  "pattern.any": "что угодно, в том числе пустота",
  "pattern.star": "ноль или больше повторов предыдущего",
  "pattern.plus": "один или больше повторов",
  "pattern.maybe": "ноль или один повтор",
  "pattern.count": "от двух до пяти повторов",
  "pattern.digit": "любая цифра",
  "pattern.space": "пробел, табуляция или перенос строки",
  "pattern.word": "буква, цифра или подчёркивание",
  "pattern.set": "любой один из символов a, b или c",
  "pattern.not": "любой один символ, кроме a, b и c",
  "pattern.range": "любая одна буква из диапазона",
  "pattern.or": "a или b",
  "pattern.group": "скобки группируют, так что это ab, abab, ababab",
  "pattern.escape":
    "точка как символ, а не «любой символ»: обратный слэш снимает особое значение со " +
    "следующего за ним знака",
  "faq.conditionC":
    "amount — это сумма, которую списал получатель, в его собственной валюте, и она никогда " +
    "не отрицательная: куда пошли деньги, говорит direction — income или expense. Поле, " +
    "которого у операции нет, не подходит ни под что: строка без города не попадает ни в " +
    "условие о городе, ни в обратное ему.",
  "faq.strict": "Если подходят сразу два условия",
  "faq.strictA":
    "Решает более строгое, поэтому короткое предложение само становится запасным под " +
    "длинными. Строгость — это насколько сравнение сужает круг: строже всего назвать одно " +
    "значение, затем несколько, затем шаблон, затем открытый промежуток вроде amount > " +
    "200000; меньше всего сужает исключение значений через !=.",
  "faq.strictB":
    "Сравнения, соединённые and, складываются, поэтому предложение, где их больше, обычно и " +
    "выигрывает; предложение с or считается по своей более слабой половине, ведь операции " +
    "достаточно подойти к одной стороне. Поэтому для платежа на 210000 правило amount in " +
    "(50000, 210000) победит правило amount > 200000: то, которое знает сумму, её и имело в " +
    "виду. А description = \"…\" называет одно значение — самый строгий род сравнения, поэтому " +
    "правило, назвавшее одного получателя, всё равно сильнее любого шаблона или промежутка.",
  "faq.strictC":
    "Порядок, в котором вы записали правила, ничего не меняет. Запасное правило, добавленное " +
    "последним, не забирает операции у более строгих, а число, которое показывает каждое " +
    "правило, — это то, что изменил именно этот шаг: два пути к одному и тому же набору " +
    "правил могут по дороге насчитать разное и прийти к одинаковому итогу.",
  "faq.budget": "Бюджет",
  "faq.budgetA":
    "Бюджет — это план на группу категорий, а не на отдельную категорию: сначала соберите " +
    "категории в группы на странице «Категории» → «Группы», затем выберите месяц и укажите, " +
    "сколько должна стоить каждая группа. Планировать все группы не нужно, а всё, что не " +
    "входит ни в одну группу, посчитано отдельной суммой.",
  "faq.budgetB":
    "Группа стоит столько, сколько потрачено, за вычетом того, что вернулось: 10 000 на " +
    "ужины и 1 000, возвращённая другом, — это 9 000. Категории, которые для плана только " +
    "шум — скажем, перевод между своими счетами, — укажите в поле «Не учитывать».",
  "theme.system": "Тема: как в системе",
  "theme.light": "Тема: светлая",
  "theme.dark": "Тема: тёмная",
  rows: "операций: {n}",
  "rules.count": "правил: {n}",
  "categories.count": "своих категорий: {n}, ждут решения: {n2}",
  "empty.rows": "под эти условия ничего не попало",
  "empty.rules": "правил пока нет",
  "empty.categories": "своих категорий пока нет",
  "empty.unreviewed": "все названия разобраны",
  unreviewed: "без категории",
  "byHand.title": "категория изменена вручную — правила её не трогают",
  "editor.forMerchant": "определено правилом для «{name}»",
  "editor.thisRow": "только эту строку",
  "editor.release": "вернуть по правилу",
  "editor.cancel": "отмена",
  "editor.open": "изменить категорию у «{name}»",
  "said.rule": "правило «{name}» → {category}; изменено операций: {n}",
  "said.byHand": "строка изменена вручную: теперь {category}; правила её не тронут",
  "said.byRules": "строка снова «{category}» — так решили правила",
  "said.released": "правила снова решают за эту строку",
  "said.forgot": "правило «{name}» удалено",
  "said.exporting": "выгружаю то, что показано",
  "said.imported": "загружено новых операций: {n}, уже были: {n2}",
  "said.noSource": "сопоставьте колонку «source» или выберите источник из списка",
  "said.noColumn": "поле «{field}» должно быть сопоставлено колонке файла",
  "said.nothingToMatch": "в этих файлах нет ничего, что можно сопоставить",
  "said.noSources": "источники не заданы; добавьте их в настройках",
  "said.backed": "копия базы сохранена: {name}",
  "said.rates": "курсов: {stored} за {days} дн.; всё к {base}",
  "said.noCurrency": "выберите в настройках основную валюту учёта",
  "said.twoCurrencies": "выберите хотя бы две валюты",
  "said.totalIn": "основная валюта учёта — {currency}",
  "said.totalInNone": "основная валюта учёта не выбрана",
  "said.added": "добавлено: {name} ({amount})",
  "said.renamed": "«{from}» теперь {to}; изменено операций: {n}",
  "said.merged": "«{from}» объединено с «{to}»; изменено операций: {n}",
  "said.label": "«{from}» теперь считается категорией «{to}»; изменено операций: {n}",
  "said.removedCategory":
    "категория «{name}» удалена: названий без решения — {n}, затронуто операций — {n2}",
  "said.removedAlias": "«{from}» больше не считается категорией «{to}»",
  "said.unknown": "ничего не нашлось по названию «{name}»",
  "report.result": "итог",
  "report.files": "файлы",
  "report.skipped": "пропущенные записи",
  "report.unresolved": "описания без категории",
  "report.unreviewed": "названия от банков, ждущие решения",
  "report.parsed": "{name}: прочитано {n}, пропущено {n2}",
};

const LANGUAGE = (navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en";

function t(key, fallback, values = {}) {
  const template = (LANGUAGE === "ru" && RU[key]) || fallback;
  return template.replace(/{(\w+)}/g, (whole, name) =>
    name in values ? String(values[name]) : whole,
  );
}

function translate() {
  if (LANGUAGE !== "ru") {
    return;
  }
  document.documentElement.lang = "ru";
  for (const node of document.querySelectorAll("[data-i18n]")) {
    const text = RU[node.dataset.i18n];
    if (text) {
      node.textContent = text;
    }
  }
}

const BUCKETS = {
  "(uncategorised)": ["unreviewed", "uncategorised"],
  "(no group)": ["report.noGroup", "no group"],
};

function groupName(group) {
  const bucket = BUCKETS[group];
  return bucket ? t(bucket[0], bucket[1]) : group;
}

export { LANGUAGE, t, translate, groupName };
