/*
 * bms — the page.
 *
 * Vanilla, no build step, no framework. Nothing here decides anything about
 * money: every figure and every category on screen came from the server, which
 * runs the same use cases as the command line. This file fetches, renders and
 * asks; it never computes a total.
 */

const THEMES = ["system", "light", "dark"];
const MARKS = { system: "◐", light: "☀", dark: "☾" };

/*
 * Russian, for a browser that asks for it. English is what the markup already
 * says, so only the other language needs a table: a key with no entry here
 * keeps whatever the page was written in, which is the right failure.
 *
 * The server answers in English — a malformed date, a condition that will not
 * read — because those are diagnostics about a request, not prose for a
 * reader. Everything the page says for itself is here.
 */
const RU = {
  title: "bms — бюджет",
  "nav.ledger": "Операции",
  "nav.report": "Отчёт",
  "nav.rules": "Правила",
  "nav.categories": "Категории",
  "tool.import": "Загрузить выписку",
  "tool.export": "Выгрузить в CSV",
  "nav.budget": "Бюджет",
  "nav.groups": "Группы",
  "groups.note":
    "Группа — это несколько категорий, которые планируются вместе, и из групп состоит " +
    "страница «Бюджет». Категория одновременно состоит только в одной группе, поэтому поле " +
    "ниже предлагает только те, что пока ни в одной: чтобы перенести категорию, уберите её " +
    "из группы крестиком и выберите заново.",
  "groups.group": "Группа",
  "groups.categories": "Категории",
  "groups.categoriesHint":
    "сколько угодно — все, что относятся к одному; только те, что ещё не в группе",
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
  "budget.excludeHint": "категории, которые бюджет пропускает — и в таблице, и на диаграмме",
  "budget.ungrouped": "Вне групп",
  "budget.ungroupedHint": "не входит ни в одну группу",
  "budget.note":
    "Запланируйте, сколько должна стоить группа категорий в этом месяце. Сумма сохраняется в " +
    "той валюте, в которой вы её ввели, а возвраты вычитаются из расходов.",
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
  "settings.incomeGroupsHint":
    "группы, через которые приходят деньги: в графике прибыли они считаются доходом и не " +
    "попадают в расходы",
  "budget.income": "Ожидаемый доход",
  "budget.received": "Пришло",
  "budget.receivedHint": "через группы доходов",
  "budget.expect": "Запланировать",
  "profit.title": "Прибыль",
  "profit.month": "мес.",
  "profit.months": "мес.",
  "profit.note":
    "Сколько пришло за вычетом того, сколько ушло, начиная с месяца выше. Доход — это " +
    "то, что принесли группы, указанные в настройках; всё остальное считается расходом.",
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
  "settings.save": "Сохранить",
  "rates.title": "Загрузить курсы валют",
  "rates.note":
    "Один запрос в неделю за выбранный период и ещё один на его последний день, с {site}. " +
    "С этого компьютера уходят только код валюты и дата.",
  "rates.currencies": "Валюты",
  "rates.currenciesHint": "не меньше двух; хранятся только курсы между ними",
  "rates.pick": "выберите хотя бы две",
  "rates.skipped": "дней, за которые у сайта ничего нет: {skipped}",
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
  "filter.bank": "Банк",
  "filter.direction": "Приход или расход",
  "filter.leaveOut": "Не показывать",
  "filter.excludeCategories": "Категории",
  "filter.excludeDescriptions": "Описание содержит",
  "filter.excludeDescriptionsHint": "Enter, чтобы добавить",
  "ledger.note": "Нажмите на категорию, чтобы изменить её.",
  "column.date": "Дата",
  "column.category": "Категория",
  "column.description": "Описание",
  "column.bank": "Банк",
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
  "dimension.source": "Банк",
  "matching.literal": "по описанию",
  "matching.condition": "по условию",
  remove: "убрать",
  edit: "исправить",
  "said.notOnTheList": "«{name}» нет в списке",
  "report.byCategory": "по категориям",
  "report.byGroup": "по группам",
  "report.byMonth": "по месяцам",
  "report.byBank": "по банкам",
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
  "rules.note": "Правило решает категорию для одного описания — и сейчас, и впредь.",
  "rules.description": "Описание или условие",
  "rules.condition": "Это условие",
  "rules.conditionHint": "предложение об операции; см. «Справка»",
  "rules.save": "Сохранить правило",
  "rules.test": "Проверить",
  "rules.preview": "Что сделает это правило",
  "preview.now": "Сейчас",
  "preview.wouldBe": "Станет",
  "preview.count": "подходит: {n} · изменится: {moving}",
  "preview.kept":
    "Из них {n} останутся как есть: их решило более строгое правило, они уже в этой " +
    "категории или изменены вручную.",
  "preview.unchanged": "останется как есть",
  "preview.emptyCondition": "ни одна операция не подходит под это условие",
  "preview.emptyLiteral": "ни у одной операции нет ровно такого описания",
  "preview.notTicked":
    "Это читается как условие, но проверялось как обычное описание. Отметьте выше «Это " +
    "условие» и проверьте ещё раз.",
  "preview.more": "и ещё {n}",
  "said.nothingToTest": "сначала введите описание или условие",
  "categories.note": "Если переименовать категорию в уже существующую, две сольются в одну.",
  "categories.from": "Категория или название от банка",
  "categories.to": "Новое название",
  "categories.rename": "Переименовать",
  "categories.waiting": "Ждут решения",
  "categories.waitingNote": "Нажмите на название, чтобы перенести его в поле выше.",
  "import.title": "Загрузка выписки",
  "import.note": "Один и тот же файл можно загружать сколько угодно раз: операции не задвоятся.",
  "import.bank": "Банк",
  "import.files": "Файлы выписок",
  "entry.title": "Новая операция",
  "entry.note": "Сумма всегда положительная; знак определяет выбор рядом.",
  "entry.date": "Дата",
  "entry.bank": "Банк",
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
  "review.title": "Разбор названий от банков",
  "review.note": "Скажите один раз, что значит каждое название от банка; ответ запомнится.",
  "review.category": "Ваша категория",
  "review.hint": "своя или новая — как вы сами это называете",
  "review.save": "Сохранить",
  "review.split": "Здесь собрано разное",
  "review.skip": "Пропустить",
  "review.keep": "Оставить «{name}»",
  "review.start": "Разобрать названия",
  "review.progress": "название {n} из {n2}",
  "review.facts": "операций: {n}",
  "review.alsoSpelled": "ещё пишется: {name}",
  "review.splitting": "«{name}»: описание {n} из {n2}",
  "review.ruleCategory": "Категория для этого описания",
  "review.ruleHint": "это станет правилом: все операции с таким описанием попадут в неё",
  "review.saveRule": "Сохранить правило",
  "review.leaveRest": "Остальное оставить",
  "review.tally": "оставлено {n}, перенесено {n2}, правил {n3}, пропущено {n4}",
  "said.typeACategory": "сначала впишите категорию",
  "said.allReviewed": "все названия от банков уже разобраны",
  "said.reviewed": "разобрано: оставлено {n}, перенесено {n2}, правил {n3}, пропущено {n4}",
  "said.nothingReviewed": "ничего не изменилось",
  "said.changed": "исправлено: {name} ({amount})",
  "said.removedRow": "удалено: {name} ({amount})",
  "nav.about": "Справка",
  "faq.what": "Что это такое?",
  "faq.whatA":
    "Программа держит выписки в одном файле на этом компьютере, раскладывает операции по вашим " +
    "категориям и подводит итоги. Наружу ничего не уходит.",
  "faq.in": "Откуда берутся операции?",
  "faq.inA":
    "Из выписки, которую выгрузил банк, или вручную — для того, чего в выписках нет, например " +
    "наличных. Один и тот же файл можно загружать сколько угодно раз: операции не задвоятся.",
  "faq.category": "Что такое категория?",
  "faq.categoryA":
    "Ваше слово для вида трат. Банк ставит на операции свои названия; категория — это то, чем " +
    "они для вас являются. Если переименовать категорию, вместе с ней переедут её операции, " +
    "а если назвать её так же, как уже существующую, две сольются в одну.",
  "faq.rule": "Что такое правило?",
  "faq.ruleA":
    "Правило говорит, что значит одно описание: все операции с ним попадут в выбранную " +
    "категорию — и уже загруженные, и будущие. Когда вы меняете категорию в списке операций, " +
    "правило как раз и записывается.",
  "faq.condition": "Что такое условие?",
  "faq.conditionA":
    "Правило сразу для многих операций: предложение, которое правило применяет ко всякой " +
    "операции, о которой оно верно. Служба такси пишет каждую поездку по-своему, а поездку и " +
    "чаевые проводит под одним именем, поэтому " +
    'description like "Uber\\*.*" and amount > 200000 — это поездки, а ' +
    'description like "Uber\\*.*" and amount in (5000, 10000, 20000) — чаевые.',
  "faq.conditionB":
    "В предложении есть поле, сравнение и значение; несколько таких можно соединить словами " +
    "and и or. Поля: description, amount, currency, bank, category, type, city, mcc и " +
    "direction. Сравнения: =, !=, <, <=, >, >=, like, in и not in; после «in» идёт список в " +
    "скобках, а «like» принимает шаблон — о нём чуть ниже.",
  "faq.pattern": "Как написать шаблон для «like»",
  "faq.patternA":
    "Шаблон описывает значение целиком, как = и in, а не его кусок. description like " +
    '"Uber" — это описание «Uber» и никакое другое; чтобы поймать слово где угодно, ' +
    'поставьте .* с обеих сторон: description like ".*Uber.*". Заглавные и строчные буквы ' +
    "не различаются в любом случае.",
  "faq.patternB":
    "Обратный слэш нужен перед символами . * + ? | ( ) [ ] { } ^ $ \\ — и перед \", иначе " +
    "она закончит шаблон. Поэтому для платежа, записанного как Uber* TRI, нужно " +
    'description like "Uber\\*.*": звёздочка здесь часть имени получателя, а не повтор.',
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
  "faq.try": "Можно ли проверить правило до сохранения?",
  "faq.tryA":
    "Кнопка «Проверить» рядом с «Сохранить правило» показывает, что сделало бы сохранение, " +
    "ничего при этом не делая: не создаётся ни правило, ни категория, ни одна операция не " +
    "меняется. Предложение, которое не читается, тут же отклоняется с указанием слова, на " +
    "котором разбор остановился, — тем же отказом, что и при сохранении.",
  "faq.tryB":
    "Показываются два числа, и важна именно разница между ними. Правило может подходить к ста " +
    "строкам и изменить три: строки более строгого правила остаются за ним, строка, " +
    "изменённая вручную, не подчиняется никому, а строке, которая уже в этой категории, " +
    "некуда переходить. Такие строки всё равно перечислены — серым, с пометкой «останется " +
    "как есть», — чтобы «правило ничего не ловит» и «правило верное, но его опередили» не " +
    "выглядели одинаково. Обещанное число совпадает с тем, что сообщит сохранение.",
  "faq.strict": "А если подходят сразу два условия?",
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
    "виду. А правило, написанное на одно описание, сильнее любого условия, сколь угодно " +
    "строгого.",
  "faq.strictC":
    "Порядок, в котором вы записали правила, ничего не меняет. Запасное правило, добавленное " +
    "последним, не забирает операции у более строгих, а число, которое показывает каждое " +
    "правило, — это то, что изменил именно этот шаг: два пути к одному и тому же набору " +
    "правил могут по дороге насчитать разное и прийти к одинаковому итогу.",
  "faq.many": "Почему изменилась не одна строка, а много?",
  "faq.manyA":
    "Потому что категория принадлежит не строке, а тому, кому вы платите. Если именно эта " +
    "строка — исключение (один и тот же человек вернул долг, а в другой раз заплатил за " +
    "услугу), выберите «только эту строку»: правила её больше не тронут.",
  "faq.waiting": "Что значит «ждут решения»?",
  "faq.waitingA":
    "Это названия, которые поставили банки, и о них вы ещё ничего не решили. Кнопка «Разобрать " +
    "названия» на странице «Категории» проведёт по ним по одному: оставить, перенести в свою " +
    "категорию или разделить по описаниям, если под одним названием собрано разное.",
  "faq.frozen": "Почему нельзя изменить строку из выписки?",
  "faq.frozenA":
    "Это запись банка о том, что произошло. Если её изменить, при следующей загрузке той же " +
    "выписки программа её не узнает и добавит прежнюю строку второй раз. Категорию у неё " +
    "менять можно всегда, а строку, добавленную вручную, — исправлять и удалять целиком.",
  "faq.transfers": "Как убрать переводы из отчёта?",
  "faq.transfersA":
    "Впишите категорию или слово из описания в «Не показывать». Именно это отличает отчёт о " +
    "тратах от отчёта о деньгах, переложенных со своего счёта на свой.",
  "faq.filters": "Запоминаются ли фильтры?",
  "faq.filtersA":
    "Да, в этом браузере, так что страница открывается там же, где вы её оставили. Кнопка " +
    "«Сбросить» их забывает. Фильтры действуют и на список операций, и на отчёт.",
  "faq.filtersB":
    "«Группа» — единственный фильтр, который спрашивает не о том, что написано в строке: он " +
    "проверяет, входит ли категория строки в одну из выбранных групп, так что одна метка " +
    "заменяет все категории группы. Строка, категория которой ни в одной группе, в такой " +
    "выбор не попадает — так же, как операция без категории не попадает в фильтр по категории.",
  "faq.currencies": "Почему итог считается по каждой валюте отдельно?",
  "faq.currenciesA":
    "Потому что каждый из них точен. Чтобы их сложить, нужен курс, а курс — это факт об " +
    "определённом дне, и программа знает его, только если вы его загрузили. Поэтому итоги по " +
    "валютам — это запись, а общий итог рядом с ними — оценка, и он помечен знаком ≈.",
  "faq.currenciesB":
    "Чтобы получить общий итог, выберите валюту в настройках и нажмите «Загрузить курсы». " +
    "Пересчёт идёт по курсам на последний день выбранного периода; если курсов на этот день " +
    "нет, берётся ближайший день, и его дата появляется в скобках рядом с заголовком. Валюта, " +
    "для которой курса нет, названа под цифрой, а не молча выброшена из неё.",
  "faq.currenciesC":
    "По тем же курсам строится таблица в конце каждого отчёта — «Всё это в» вашей основной " +
    "валюте. Это тот же отчёт, но валюты каждой строки сложены, а этого точные таблицы не " +
    "умеют: категория, оплаченная и в евро, и в донгах, — это там две строки, и сравнить их " +
    "между собой нечем. Таблица производная, поэтому она отделена: пунктирная рамка, знак ≈ " +
    "у каждой цифры и пометка рядом со строкой, которой не хватило курса. Точные таблицы " +
    "выше остаются прежними.",
  "faq.budget": "Как устроен бюджет?",
  "faq.budgetA":
    "План ставится на группу, а не на отдельную категорию. Никто не планирует кафе, " +
    "рестораны и доставку по отдельности — планируют еду вне дома. Соберите категории в " +
    "группы на странице «Категории» → «Группы», а здесь выберите месяц и укажите, сколько " +
    "должна стоить каждая группа. Планировать все группы не нужно — у той, что вы " +
    "пропустили, просто не будет черты, которую нельзя переходить, — а всё, что не входит " +
    "ни в одну группу, посчитано отдельной суммой: деньги, ушедшие туда, куда вы и не " +
    "собирались планировать, стоит видеть.",
  "faq.budgetC":
    "Группа стоит столько, сколько потрачено, за вычетом того, что вернулось: 10 000 на " +
    "ужины и 1 000, возвращённая другом, — это 9 000. Группа, которая принесла больше, чем " +
    "забрала, стоит меньше нуля, и её сумма отрицательна — значит, и план может быть " +
    "отрицательным, для группы, через которую вы ожидаете получать деньги. Её полоса тогда " +
    "зеленеет, когда вам заплатили больше плана, и краснеет, когда меньше. Категории, " +
    "которые для плана только шум — скажем, перевод между своими счетами, — укажите в поле " +
    "«Не учитывать»: оно хранится в базе рядом с основной валютой, а не в этом браузере.",
  "faq.budgetB":
    "План хранится в той валюте, в которой вы его ввели. Смена основной валюты в настройках " +
    "ничего не пересчитывает и ничего не теряет: март остаётся тем, что вы решили в марте, " +
    "а страница пересчитывает его для сравнения и помечает цифру знаком ≈, как это делает " +
    "отчёт. Для сравнения с тратами в другой валюте нужны загруженные курсы, и страница " +
    "говорит, на какой день они были.",
  "faq.profit": "Как считается прибыль?",
  "faq.profitA":
    "Сколько пришло за вычетом того, сколько ушло, по месяцам. Укажите рядом с планом, " +
    "сколько месяц должен принести, и назовите в настройках группы, через которые деньги " +
    "действительно приходят, — зарплата, клиент, половина аренды от соседа. Эти группы — " +
    "сторона дохода; все остальные — сторона расходов.",
  "faq.profitD":
    "Группа, названная доходной, заодно уходит из самого бюджета: она перестаёт быть " +
    "строкой в таблице месяца, план на неё ни на что не влияет, а то, что она принесла, " +
    "показывается как «Пришло». Группа, через которую деньги приходят, — не то, чему " +
    "планируют стоимость.",
  "faq.profitB":
    "Это разделение важнее, чем кажется. Сумма группы здесь — это уже расходы за вычетом " +
    "доходов, поэтому группа с зарплатой стоит меньше нуля; если считать её и доходом, и " +
    "расходом, она прибавится один раз и вычтется второй как отрицательная, и прибыль " +
    "окажется в полтора раза больше настоящей — неверное число, которое выглядит вполне " +
    "правдоподобно. Поэтому группа всегда по одну сторону вычитания, и никогда по обе.",
  "faq.profitC":
    "Месяц, на который ничего не запланировано, — это разрыв в линии плана, а не точка на " +
    "нуле: никто не предсказывал выйти в ноль, просто ничего не предсказывал. Что " +
    "произошло в этом месяце, рисуется в любом случае.",
  "faq.group": "Что такое группа?",
  "faq.groupA":
    "Несколько категорий, которые планируются вместе, — и единственное, на что страница " +
    "«Бюджет» ставит план. Категория входит ровно в одну группу, поэтому форма предлагает " +
    "только те категории, что пока ни в одной; чтобы перенести категорию, уберите её из " +
    "группы крестиком и выберите заново. Переименование группы в уже существующую сливает " +
    "обе — категории объединяются, а планы на каждый месяц складываются, потому что " +
    "складываются и траты.",
  "faq.groupB":
    "Группы живут на странице «Категории», потому что вопрос «что с чем вместе» — это " +
    "вопрос о категориях. Переименование или слияние категории там оставляет её в своей " +
    "группе; удаление — забирает.",
  "faq.rates": "Что именно загружает «Загрузить курсы»?",
  "faq.ratesA":
    "Один запрос в неделю за указанный период и ещё один на его последний день — именно на " +
    "этот день пересчитывается отчёт за такой период. Месяц — это пять запросов, год — " +
    "пятьдесят три. Запрашивать каждый день значило бы сотни обращений к бесплатному сервису " +
    "ради цифры, которая в любом случае оценка; между двумя запросами отчёт отстоит от своей " +
    "даты лишь на несколько дней.",
  "faq.ratesB":
    "Сохраняются только отмеченные вами валюты, поэтому на день приходится два-три курса, а " +
    "не две сотни, которые публикует сайт. Повторная загрузка того же периода безопасна: " +
    "день, прочитанный снова, исправляется, а не задваивается. День, за который у сайта " +
    "ничего нет (например, ещё не наступивший), считается и пропускается.",
  "faq.online": "Уходит ли что-нибудь с моего компьютера?",
  "faq.onlineA":
    "Только когда вы нажимаете «Загрузить курсы», и только код валюты и дата. Это " +
    "единственный запрос bms в интернет; перед ним программа спрашивает разрешения и " +
    "называет сайт. Ничего не происходит по расписанию, никакие суммы и описания не " +
    "отправляются, а всё остальное в программе вообще не открывает соединений.",
  "faq.backup": "Что делает «Копия базы»?",
  "faq.backupA":
    "Сохраняет копию всей базы рядом с ней, с именем по дате и минуте. Существующую копию " +
    "никогда не перезаписывает.",
  "faq.export": "Что я получу при выгрузке?",
  "faq.exportA":
    "Те строки, которые отобраны фильтрами, в виде CSV для таблиц: колонки разделены точкой с " +
    "запятой, так что Excel откроет файл без уговоров.",
  "faq.private": "Что-нибудь уходит с компьютера?",
  "faq.privateA":
    "Нет. Сервер слушает только этот компьютер, а база — обычный файл на вашем диске. Никто не " +
    "спрашивает, кто вы, потому что снаружи до неё не дотянуться.",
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
  "said.released": "правила снова решают за эту строку",
  "said.forgot": "правило «{name}» удалено",
  "said.exporting": "выгружаю то, что показано",
  "said.imported": "загружено новых операций: {n}, уже были: {n2}",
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

/* The language the page speaks: Russian when the browser asks for it. */
const LANGUAGE = (navigator.language || "en").toLowerCase().startsWith("ru") ? "ru" : "en";

/*
 * One string, with `{n}`, `{n2}`, `{name}`, `{category}`, `{from}` and `{to}`
 * filled in. The English text is the fallback the caller passes, so the page
 * reads properly whether or not a key was ever added to the table.
 */
function t(key, fallback, values = {}) {
  const template = (LANGUAGE === "ru" && RU[key]) || fallback;
  return template.replace(/{(\w+)}/g, (whole, name) =>
    name in values ? String(values[name]) : whole,
  );
}

/* Put the page into Russian, where the markup said a string was translatable. */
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

const state = {
  view: "transactions",
  groupBy: "category",
  /* Which half of the categories view is showing. */
  panel: "vocabulary",
  /* The currency the accounts are kept in, or null. From the database. */
  mainCurrency: null,
  /* The site rates are read from, named in the question before reading. */
  rateSite: "",
};

const $ = (id) => document.getElementById(id);

/* Columns in the report table, for the rows that span all of them. */
const REPORT_COLUMNS = 6;

/* Stands in for the category when a rule is tested without one. "What does
   this catch" is a fair question with no answer yet about where it goes, but
   a rule needs both sides, so the preview supplies one that cannot be
   mistaken for a decision. It is never stored: a preview writes nothing. */
const PREVIEW_CATEGORY = "?";

/* What the store calls the two buckets that are not really names: rows
   nobody has categorised, and categories in no budget group. `UNCATEGORISED`
   and `UNGROUPED` in `sqlite.rs`. They are labels, not messages, so the page
   says them in its own language. */
const BUCKETS = {
  "(uncategorised)": ["unreviewed", "uncategorised"],
  "(no group)": ["report.noGroup", "no group"],
};

/* A row's name as a reader should see it. */
function groupName(group) {
  const bucket = BUCKETS[group];
  return bucket ? t(bucket[0], bucket[1]) : group;
}

/* ---------- theme ---------- */

function applyTheme(theme) {
  const root = document.documentElement;
  if (theme === "system") {
    root.removeAttribute("data-theme");
  } else {
    root.setAttribute("data-theme", theme);
  }
  // What the browser draws itself — the scrollbar, the controls it has not
  // been told about — follows this and nothing else.
  root.style.colorScheme = theme === "system" ? "" : theme;
  // And if there is a window around this page, it is told too. Not so that it
  // can do anything now, but so that the next time it opens it can paint
  // itself this colour before there is a page in it: an empty window is white
  // otherwise, which is a second of glare in front of a dark ledger.
  try {
    window.ipc?.postMessage(`theme:${theme}`);
  } catch {
    // A browser tab has no window to tell, which is the usual case.
  }
  const button = $("theme");
  $("theme-mark").textContent = MARKS[theme];
  const label = t(`theme.${theme}`, `Theme: ${theme}`);
  button.title = label;
  button.setAttribute("aria-label", label);
}

function initTheme() {
  let stored = "system";
  try {
    stored = localStorage.getItem("bms-theme") || "system";
  } catch {
    // Private windows and blocked site data: the default is still a theme.
  }
  applyTheme(THEMES.includes(stored) ? stored : "system");
  $("theme").addEventListener("click", () => {
    const current = document.documentElement.getAttribute("data-theme") || "system";
    const next = THEMES[(THEMES.indexOf(current) + 1) % THEMES.length];
    applyTheme(next);
    try {
      localStorage.setItem("bms-theme", next);
    } catch {
      // A theme that cannot be remembered is still worth applying.
    }
  });
}

/* ---------- talking to the server ---------- */

let statusTimer = null;

function say(message, bad = false) {
  const box = $("status");
  box.textContent = message;
  box.classList.toggle("bad", bad);
  box.classList.add("shown");
  clearTimeout(statusTimer);
  statusTimer = setTimeout(() => box.classList.remove("shown"), bad ? 8000 : 4000);
}

async function api(path, options = {}) {
  // Only a string body is JSON; a FormData one must keep the multipart
  // content type the browser writes, boundary and all.
  const json = typeof options.body === "string";
  const response = await fetch(path, {
    headers: json ? { "content-type": "application/json" } : {},
    ...options,
  });
  const body = await response.json().catch(() => null);
  if (!response.ok) {
    throw new Error((body && body.error) || `${response.status} ${response.statusText}`);
  }
  return body;
}

async function send(path, payload) {
  return api(path, { method: "POST", body: JSON.stringify(payload) });
}

/* ---------- filters ---------- */

/*
 * Everything in the panel is the page's own state rather than a form control:
 * chips and a period are not things `<form>` knows how to hold. `FormData`
 * still carries the two bounds and the direction, because those are inputs; the
 * rest is read from the fields below.
 *
 * Anything you *click* takes effect at once — a period, a chip, a direction —
 * and anything you *type* takes effect when you press Enter or Apply. Nothing
 * on screen is ever a choice the ledger has not been told about.
 */

/* Where the panel is remembered between visits. */
const FILTERS_KEY = "bms-filters";

/* The list-backed fields, by the name their ids are built from. */
const picked = {};

/* The free-text one: descriptions are words, not a list to choose from. */
let excludedDescriptions = null;

/* Which currencies a reading of the rates should cover. Not part of the
   panel: it belongs to the rates form, and is neither saved nor reset. */
let ratesCurrencies = null;

/* Which categories the budget page leaves out. A setting, not a filter: it
   is kept in the database, so it is the same wherever the page is opened. */
let budgetExcluded = null;
let groupCategories = null;
let incomeGroups = null;

function filterQuery() {
  // Anything still sitting in a box counts: a value typed and not turned into
  // a chip would otherwise be dropped without a word.
  for (const field of Object.values(picked)) {
    field.take();
  }
  excludedDescriptions.take();

  const params = new URLSearchParams();
  for (const [name, value] of new FormData($("filters")).entries()) {
    const text = String(value).trim();
    if (text) {
      params.set(name, text);
    }
  }
  // Every list crosses as lines, which is how the server reads "any of these".
  const lines = (values) => values.join("\n");
  if (picked.category.values.length) {
    params.set("category", lines(picked.category.values));
  }
  if (picked.group.values.length) {
    params.set("group", lines(picked.group.values));
  }
  if (picked.currency.values.length) {
    params.set("currency", lines(picked.currency.values));
  }
  if (picked.source.values.length) {
    params.set("source", lines(picked.source.values));
  }
  if (picked["exclude-category"].values.length) {
    params.set("exclude_categories", lines(picked["exclude-category"].values));
  }
  if (excludedDescriptions.values.length) {
    params.set("exclude", lines(excludedDescriptions.values));
  }
  return params;
}

/* Show what the filters now select, and remember them for next time. */
function applyFilters() {
  saveFilters();
  guard(LOADERS[state.view]);
}

/* ---------- the panel, remembered ---------- */

function filterState() {
  return {
    from: $("from").value,
    to: $("to").value,
    kind: document.querySelector('#filters input[name="kind"]:checked').value,
    picked: Object.fromEntries(
      Object.entries(picked).map(([name, field]) => [name, field.values]),
    ),
    descriptions: excludedDescriptions.values,
  };
}

function saveFilters() {
  try {
    localStorage.setItem(FILTERS_KEY, JSON.stringify(filterState()));
  } catch {
    // A private window cannot remember a filter. It can still apply one.
  }
}

/*
 * Put the panel back the way it was left.
 *
 * Read defensively: this is last session's shape, which a later version of the
 * page may not recognise, and a filter that cannot be restored must not stop
 * the ledger from loading.
 */
function loadFilters() {
  let saved = null;
  try {
    saved = JSON.parse(localStorage.getItem(FILTERS_KEY) || "null");
  } catch {
    saved = null;
  }
  if (!saved || typeof saved !== "object") {
    return;
  }
  const list = (values) => (Array.isArray(values) ? values.filter((v) => typeof v === "string") : []);
  setPeriod(PERIOD_FIELDS.filters, saved.from || "", saved.to || "");
  for (const [name, field] of Object.entries(picked)) {
    field.set(list(saved.picked && saved.picked[name]));
  }
  excludedDescriptions.set(list(saved.descriptions));
  const kind = document.querySelector(`#filters input[name="kind"][value="${saved.kind || ""}"]`);
  if (kind) {
    kind.checked = true;
  }
}

function forgetFilters() {
  try {
    localStorage.removeItem(FILTERS_KEY);
  } catch {
    // Nothing was remembered, so nothing needs forgetting.
  }
}

/* ---------- chips ---------- */

/* One chip: the value, and the × that takes it off again. */
function chip(value, remove) {
  const tag = element("li", "chip-tag");
  tag.append(element("span", null, value));
  const off = element("button", "chip-x", "×");
  off.type = "button";
  off.setAttribute("aria-label", `${t("remove", "remove")} ${value}`);
  off.addEventListener("click", remove);
  tag.append(off);
  return tag;
}

/*
 * A field of words nobody can offer a list for: type one, Enter keeps it.
 *
 * "Descriptions containing" is the only one of these left — a category or a
 * bank is something the database knows, and those are pickers.
 */
function chipField(boxId, listId) {
  const field = { values: [] };

  field.render = () => {
    $(listId).replaceChildren(
      ...field.values.map((value) =>
        chip(value, () => {
          field.values = field.values.filter((kept) => kept !== value);
          field.render();
          applyFilters();
        }),
      ),
    );
  };

  field.set = (values) => {
    field.values = values;
    field.render();
  };

  field.clear = () => {
    field.values = [];
    $(boxId).value = "";
    field.render();
  };

  /* Take what the box holds, if anything, and keep it as a chip. */
  field.take = () => {
    const typed = $(boxId).value.trim();
    if (!typed) {
      return false;
    }
    if (!field.values.includes(typed)) {
      field.values.push(typed);
      field.render();
    }
    $(boxId).value = "";
    return true;
  };

  const box = $(boxId);
  box.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      // Enter belongs to the chip, not to the form around it.
      event.preventDefault();
      if (field.take()) {
        applyFilters();
      }
    }
  });
  // Leaving the box with something in it keeps it too: with no Apply button,
  // a word typed and abandoned would otherwise never be asked about.
  box.addEventListener("change", () => {
    if (field.take()) {
      applyFilters();
    }
  });
  return field;
}

/* ---------- a field that picks from a list ---------- */

/*
 * Click it and the list drops down; click a value and it becomes a chip; click
 * again for the next one. Typing narrows the list, Enter takes what is
 * highlighted, Backspace in an empty box takes the last chip off.
 *
 * The values are what the database holds — categories, banks, currencies — so
 * a filter always names something that exists, and several of them read as
 * "any of these".
 */
function pickerField(
  name,
  emptyKey = "any",
  emptyEnglish = "any",
  /* What a change means. For the filter panel it is "run the query again";
     the rates form has a button of its own, so for that one it is nothing. */
  changed = () => applyFilters(),
) {
  const box = $(`pick-${name}`);
  const list = $(`options-${name}`);
  const field = { values: [], options: [], active: -1 };

  const left = () => {
    const typed = box.value.trim().toLowerCase();
    const taken = field.values.map((value) => value.toLowerCase());
    return field.options.filter(
      (option) =>
        !taken.includes(option.toLowerCase()) && option.toLowerCase().includes(typed),
    );
  };

  const close = () => {
    list.hidden = true;
    box.setAttribute("aria-expanded", "false");
    field.active = -1;
  };

  const show = () => {
    const options = left();
    if (!options.length) {
      close();
      return;
    }
    list.replaceChildren(
      ...options.map((option, at) => {
        const item = element("li", at === field.active ? "is-active" : null, option);
        item.setAttribute("role", "option");
        item.setAttribute("aria-selected", String(at === field.active));
        // On the press rather than the click: a click would land after the box
        // had already lost focus, and the list would be gone. Stopped here as
        // well, because picking redraws the list — the dismissal below would
        // then find this very item detached, read that as a press outside, and
        // put the list away just as the reader reached for the next value.
        item.addEventListener("pointerdown", (event) => {
          event.preventDefault();
          event.stopPropagation();
          add(option);
        });
        return item;
      }),
    );
    list.hidden = false;
    box.setAttribute("aria-expanded", "true");
  };

  const add = (value) => {
    if (!field.values.includes(value)) {
      field.values.push(value);
      field.render();
      changed();
    }
    box.value = "";
    field.active = -1;
    show();
  };

  field.render = () => {
    $(`chips-${name}`).replaceChildren(
      ...field.values.map((value) =>
        chip(value, () => {
          field.values = field.values.filter((kept) => kept !== value);
          field.render();
          changed();
        }),
      ),
    );
    // What an empty field means: every category, or no exclusion at all.
    box.placeholder = field.values.length ? "" : t(emptyKey, emptyEnglish);
  };

  /* Offer these values, keeping whatever is already chosen. */
  field.offer = (options) => {
    field.options = options;
    if (!list.hidden) {
      show();
    }
  };

  field.set = (values) => {
    field.values = values;
    field.render();
  };

  field.clear = () => {
    field.values = [];
    box.value = "";
    close();
    field.render();
  };

  /* Commit what the box holds, if it names one of the options. */
  field.take = () => {
    const typed = box.value.trim();
    if (!typed) {
      return false;
    }
    const match = left().find((option) => option.toLowerCase() === typed.toLowerCase()) || left()[0];
    box.value = "";
    close();
    if (!match) {
      say(t("said.notOnTheList", `"${typed}" is not on the list`, { name: typed }), true);
      return false;
    }
    if (!field.values.includes(match)) {
      field.values.push(match);
      field.render();
      return true;
    }
    return false;
  };

  box.addEventListener("focus", show);
  box.addEventListener("pointerdown", () => {
    // A second press on an open box closes it again, the way a select does.
    if (list.hidden) {
      setTimeout(show, 0);
    } else {
      close();
    }
  });
  box.addEventListener("input", () => {
    field.active = -1;
    show();
  });
  box.addEventListener("keydown", (event) => {
    const options = left();
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      field.active = (field.active + step + options.length + 1) % (options.length + 1) - 1;
      show();
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const chosen = options[field.active] || options[0];
      if (chosen) {
        add(chosen);
      }
      return;
    }
    if (event.key === "Escape") {
      close();
      return;
    }
    if (event.key === "Backspace" && !box.value && field.values.length) {
      field.values.pop();
      field.render();
      show();
      changed();
    }
  });
  // A press anywhere else puts the list away.
  document.addEventListener("pointerdown", (event) => {
    if (!list.hidden && !list.contains(event.target) && event.target !== box) {
      close();
    }
  });

  field.render();
  return field;
}

/* ---------- the budget ---------- */

/*
 * One month at a time, because a month is what people plan in.
 *
 * The plan is kept in whatever currency it was typed in and the spending is
 * in whatever currencies the cards were used in, so laying one against the
 * other needs a rate. Everything that needed one is marked: the heading says
 * which day the rates came from, and a figure nothing could convert is named
 * rather than quietly left out.
 */
const budget = {
  /* The month on show, as `YYYY-MM`. */
  month: null,
  /* How many months the profit chart covers, ending at that one. */
  span: 12,
};

/* This month, which is where the page opens. */
function thisMonth() {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
}

/* A month as a reader says it: "March 2026". */
function monthName(month) {
  const [year, number] = month.split("-");
  const when = new Date(Number(year), Number(number) - 1, 1);
  return new Intl.DateTimeFormat(LANGUAGE, { month: "long", year: "numeric" }).format(when);
}

/* Step `count` months from the one on show. */
function stepMonth(count) {
  const [year, number] = budget.month.split("-").map(Number);
  const when = new Date(year, number - 1 + count, 1);
  budget.month = `${when.getFullYear()}-${String(when.getMonth() + 1).padStart(2, "0")}`;
  guard(loadBudget);
}

/*
 * One category's bar: what was spent, with the plan marked across it.
 *
 * Each row is scaled to itself — the track is the larger of the plan and the
 * spending — so the bar answers the question actually being asked, which is
 * how much of *this* plan is gone. Scaled against the widest row on the page
 * instead, a category planned at three thousand beside one planned at two
 * hundred thousand is a bar too short to read, and comparing categories with
 * each other is what the report's own bars are for. Past the plan the bar
 * turns, because that is the thing worth seeing at a glance.
 */
function budgetBar(line) {
  const row = element("div", "budget-row");
  // No hint for a group with no plan: the missing mark on the track already
  // says so, and a word beside it says it twice.
  const name = element("div", "budget-name", line.group);
  const track = element("div", line.over ? "budget-track is-over" : "budget-track");
  const planned = line.planned_converted ? line.planned_converted.minor : 0;
  // The track draws magnitudes, because a group can net out either way: a
  // month where more came back than went out is a negative figure, and so is
  // a plan to be paid. The signs stay on the figures beside the bar, where a
  // reader can see them; a bar cannot point backwards.
  const full = Math.max(Math.abs(planned), Math.abs(line.spent.minor));
  const spent = element("div", line.spent.minor < 0 ? "budget-spent is-income" : "budget-spent");
  spent.style.width = full > 0 ? `${(Math.abs(line.spent.minor) / full) * 100}%` : "0";
  track.append(spent);
  if (line.planned_converted && full > 0) {
    // The plan as a line across the track, which is where the bar is meant
    // to stop. On an unspent plan it sits at the far end.
    const mark = element("div", "budget-mark");
    mark.style.left = `${(Math.abs(planned) / full) * 100}%`;
    mark.title = t("budget.amount", "Planned");
    track.append(mark);
  }
  const figures = element("div", "budget-figures");
  figures.append(
    element("span", line.over ? "expense" : null, line.spent.text),
    element(
      "span",
      "muted",
      line.planned_converted ? ` / ${line.planned_converted.text}` : ` / —`,
    ),
  );
  row.append(name, track, figures);
  return row;
}

async function loadBudget() {
  $("month-name").textContent = monthName(budget.month);
  // No currency chosen means nothing to plan in; the page says so rather
  // than showing an empty table nobody can fill.
  if (!state.mainCurrency) {
    $("budget-nothing").hidden = false;
    $("budget-figures").hidden = true;
    return;
  }
  $("budget-nothing").hidden = true;
  $("budget-figures").hidden = false;
  $("budget-currency").textContent = state.mainCurrency;
  $("income-currency").textContent = state.mainCurrency;

  const month = await api(`/api/budget?month=${budget.month}`);
  // Filled in from what is stored, so the box always shows the month's own
  // figure rather than whatever was typed for the month before it.
  $("budget-income").value = month.income ? month.income.text : "";
  const card = (key, english, text, lines = []) => {
    const box = element("dl", "total");
    box.append(element("dt", null, t(key, english)), element("dd", null, text));
    for (const [label, value] of lines) {
      const line = element("div", "line");
      line.append(element("span", null, label), element("span", null, value));
      box.append(line);
    }
    return box;
  };

  const left = month.planned.minor - month.spent.minor;
  const totals = [
    card("budget.amount", "Planned", month.planned.text),
    card("budget.spent", "Spent", month.spent.text, [
      left < 0
        ? [t("budget.overBy", "over by"), money(-left)]
        : [t("budget.leftOf", "left"), money(left)],
    ]),
  ];
  if (month.converted) {
    // Something here crossed a rate, so the page says which day's and stops
    // pretending the comparison is exact.
    const note = element("dl", "total total--approximate");
    note.append(
      element("dt", null, `≈ ${month.currency}`),
      element("dd", null, month.on || "—"),
      element(
        "p",
        "total-note",
        month.exact
          ? t("budget.ratesExact", "rates of the month's last day")
          : t("budget.ratesNear", "the nearest rates loaded"),
      ),
    );
    totals.push(note);
  }
  if (month.received.minor !== 0) {
    // The income groups are not in the table below — they are not things
    // that cost anything — so this is the only place the month says what
    // came in.
    totals.push(
      card("budget.received", "Came in", month.received.text, [
        [t("budget.receivedHint", "through the income groups"), ""],
      ]),
    );
  }
  if (month.ungrouped.minor !== 0) {
    // The page is about groups, but money that went somewhere none of them
    // covers is still money, and a page that hid it would be lying.
    totals.push(
      card("budget.ungrouped", "Outside the groups", month.ungrouped.text, [
        [t("budget.ungroupedHint", "not in any group"), ""],
      ]),
    );
  }
  $("budget-totals").replaceChildren(...totals);
  offerOptions("known-groups", month.groups);
  budgetExcluded.set(month.excluded);

  $("budget-chart").replaceChildren(...month.lines.map(budgetBar));
  // The chart starts at the month on show, so stepping the month moves it.
  await loadProfit();

  fill($("budget-body"), month.lines, 5, t("budget.empty", "nothing planned yet"), (line) => {
    const tr = element("tr");
    const planned = element("td", "num", line.planned ? line.planned.text : "—");
    if (line.planned) {
      planned.append(element("span", "code", ` ${line.planned.currency}`));
    }
    const spent = element("td", "num", line.spent.text);
    const over = line.planned_converted
      ? line.planned_converted.minor - line.spent.minor
      : null;
    const rest = element("td", over !== null && over < 0 ? "num expense" : "num");
    rest.textContent = over === null ? "—" : money(over, month.currency);
    const actions = element("td", "right");
    if (line.planned) {
      const forget = element("button", "link", t("forget", "forget"));
      forget.type = "button";
      forget.addEventListener("click", () =>
        guard(async () => {
          await send("/api/budget", { month: budget.month, group: line.group });
          say(
            t("said.unplanned", `forgot the plan for ${line.group}`, {
              name: line.group,
            }),
          );
          await loadBudget();
        }),
      );
      actions.append(forget);
    }
    const name = element("td", null, line.group);
    if (line.missing.length) {
      name.append(
        element(
          "small",
          "total-note",
          t("report.missing", `no rate for ${line.missing.join(", ")}`, {
            currencies: line.missing.join(", "),
          }),
        ),
      );
    }
    tr.append(name, planned, spent, rest, actions);
    return tr;
  });
}

/* A figure in minor units, written the way the page writes money. */
function money(minor) {
  const sign = minor < 0 ? "-" : "";
  const whole = String(Math.trunc(Math.abs(minor) / 100)).replace(
    /\B(?=(\d{3})+(?!\d))/g,
    " ",
  );
  const cents = String(Math.abs(minor) % 100).padStart(2, "0");
  return `${sign}${whole}.${cents}`;
}


/* ---------- the profit chart ---------- */

/* The drawing box, in SVG user units. The viewBox scales to whatever width
   the page gives it, so these are proportions rather than pixels. */
const CHART = { width: 760, height: 260, left: 84, right: 16, top: 16, bottom: 34 };

/* Make an SVG element: `document.createElement` would make an unknown HTML
   element of the same name, which draws nothing at all. */
function svg(tag, attributes = {}) {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [name, value] of Object.entries(attributes)) {
    node.setAttribute(name, String(value));
  }
  return node;
}

/* A short label for an axis tick: thousands as `12k`, millions as `1.2M`.
   A full figure every 40 pixels would be unreadable, and the totals above
   the chart carry the exact numbers. */
function axisFigure(minor) {
  const units = minor / 100;
  const size = Math.abs(units);
  if (size >= 1_000_000) {
    return `${Math.round(units / 100_000) / 10}M`;
  }
  if (size >= 1_000) {
    return `${Math.round(units / 100) / 10}k`;
  }
  return String(Math.round(units));
}

/* Nice round values for the horizontal rules, covering `low` to `high`. */
function ticks(low, high) {
  const span = high - low || 1;
  // Aim at six intervals and take the next nice value up, which lands at
  // four or five lines: enough that a dot always has a rule near it to be
  // read against — including below zero, where the losses are.
  const rough = span / 6;
  const power = 10 ** Math.floor(Math.log10(Math.abs(rough) || 1));
  const step = [1, 2, 2.5, 5, 10].map((size) => size * power).find((size) => size >= rough)
    || power * 10;
  const marks = [];
  for (let at = Math.ceil(low / step) * step; at <= high + step / 1000; at += step) {
    marks.push(at);
  }
  return marks;
}

/* Draw the profit chart: two series of circles joined by straight lines.

   Everything is laid out from the data rather than from a fixed scale,
   because profit is signed — a run of losing months has its zero line at the
   top, a run of good ones at the bottom, and both have to read correctly. */
function drawProfit(report) {
  const chart = $("profit-chart");
  chart.replaceChildren();
  const points = report.points;
  if (!points.length) {
    return;
  }
  chart.setAttribute("viewBox", `0 0 ${CHART.width} ${CHART.height}`);

  const planned = points.filter((point) => point.planned);
  const values = [
    ...points.map((point) => point.actual_profit.minor),
    ...planned.map((point) => point.planned_profit.minor),
    // Zero is always on the chart: a profit line that never crosses it still
    // means something different above and below.
    0,
  ];
  const lowest = Math.min(...values);
  const highest = Math.max(...values);
  const marks = ticks(lowest, highest);
  // Breathing room above and below, or the highest and lowest dots sit
  // exactly on the frame: half a circle outside the plot, reading as
  // clipped rather than as the extreme of the data.
  const room = (Math.max(highest, ...marks) - Math.min(lowest, ...marks) || 1) * 0.1;
  const low = Math.min(lowest, ...marks) - room;
  const high = Math.max(highest, ...marks) + room;

  const plotWidth = CHART.width - CHART.left - CHART.right;
  const plotHeight = CHART.height - CHART.top - CHART.bottom;
  const x = (at) =>
    CHART.left + (points.length === 1 ? plotWidth / 2 : (at / (points.length - 1)) * plotWidth);
  const y = (minor) =>
    CHART.top + plotHeight - ((minor - low) / (high - low || 1)) * plotHeight;

  // The rules first, so every dot and line sits above them.
  for (const mark of marks) {
    const at = y(mark);
    chart.append(
      svg("line", {
        class: mark === 0 ? "chart-zero" : "chart-rule",
        x1: CHART.left,
        x2: CHART.width - CHART.right,
        y1: at,
        y2: at,
      }),
      svg("text", { class: "chart-tick", x: CHART.left - 8, y: at + 4, "text-anchor": "end" }),
    );
    chart.lastChild.textContent = axisFigure(mark);
  }

  // A month label every so often, so they never collide however long the run.
  const every = Math.ceil(points.length / 12);
  points.forEach((point, at) => {
    if (at % every !== 0 && at !== points.length - 1) {
      return;
    }
    const label = svg("text", {
      class: "chart-month",
      x: x(at),
      y: CHART.height - 12,
      "text-anchor": "middle",
    });
    // `2026-03` as `03/26`: the year matters on a two-year chart and the
    // month name would not fit under a dot.
    const [year, month] = point.month.split("-");
    label.textContent = `${month}/${year.slice(2)}`;
    chart.append(label);
  });

  chart.append(
    ...series(points, planned, x, y, "planned", (point) => point.planned_profit.minor),
    ...series(points, points, x, y, "actual", (point) => point.actual_profit.minor),
  );
}

/* One series: the line through its points, then a circle on each.

   `drawn` is the subset that has a value — a month nobody planned is a gap,
   not a zero, so the planned line stops and starts again around it rather
   than dipping to the axis and claiming a prediction nobody made. */
function series(points, drawn, x, y, name, pick) {
  const nodes = [];
  let run = [];
  const flush = () => {
    if (run.length > 1) {
      nodes.push(
        svg("polyline", {
          class: `chart-line chart-line--${name}`,
          points: run.map(([at, value]) => `${x(at)},${y(value)}`).join(" "),
        }),
      );
    }
    run = [];
  };
  points.forEach((point, at) => {
    if (!drawn.includes(point)) {
      flush();
      return;
    }
    run.push([at, pick(point)]);
  });
  flush();
  for (const point of drawn) {
    const at = points.indexOf(point);
    const dot = svg("circle", {
      class: `chart-dot chart-dot--${name}`,
      cx: x(at),
      cy: y(pick(point)),
      r: 4,
    });
    const title = svg("title");
    title.textContent = `${point.month} · ${money(pick(point))}`;
    dot.append(title);
    nodes.push(dot);
  }
  return nodes;
}

async function loadProfit() {
  const params = new URLSearchParams({ month: budget.month, months: String(budget.span) });
  const report = await api(`/api/budget/profit?${params}`);
  // Without the setting every group counts as spending, so the chart would
  // show a loss every month and mean nothing. Say what is missing instead.
  $("profit-nothing").hidden = report.income_groups.length > 0;

  const card = (key, english, money, hint) => {
    const box = element("dl", "total");
    box.append(element("dt", null, t(key, english)));
    box.append(element("dd", money.minor < 0 ? "expense" : "income", money.text));
    if (hint) {
      const line = element("div", "line");
      line.append(element("span", null, hint[0]), element("span", null, hint[1]));
      box.append(line);
    }
    return box;
  };
  $("profit-totals").replaceChildren(
    card("profit.plannedTotal", "Planned profit", report.planned_profit, [
      t("profit.in", "in"),
      report.planned_income.text,
    ]),
    card("profit.actualTotal", "Actual profit", report.actual_profit, [
      t("profit.in", "in"),
      report.actual_income.text,
    ]),
    card("profit.difference", "Difference", {
      minor: report.actual_profit.minor - report.planned_profit.minor,
      text: money(report.actual_profit.minor - report.planned_profit.minor),
    }),
  );
  drawProfit(report);
}

/* ---------- groups of categories ---------- */

/* The same fold the database compares labels through: `label_key` in Rust,
   `rust_label_key` in SQL. Lower case, `ё` as `е`, runs of space as one. Used
   here to tell whether a category is already in a group, which must agree
   with how the server decided to put it there. */
function labelKey(label) {
  return label.toLowerCase().replace(/ё/g, "е").trim().replace(/\s+/g, " ");
}

/* Every category there is, and the ones already spoken for. They arrive
   separately — the whole list with the metadata, the taken ones with the
   groups — so each is kept until the other turns up. */
let allCategories = [];
let groupedCategories = [];

/* Offer the group form only the categories that are in no group.
   A category belongs to one group at a time, so the rest are not choices;
   to move one, take it off its group in the table below and pick it again. */
function offerUngrouped() {
  const taken = new Set(groupedCategories.map(labelKey));
  const free = allCategories.filter((category) => !taken.has(labelKey(category)));
  groupCategories.offer(free);
  // Nothing left to pick is a state worth saying out loud: an empty box that
  // drops no list when clicked looks broken, and a tidy database reaches it.
  const box = $("pick-group-categories");
  const nothingLeft = allCategories.length > 0 && free.length === 0;
  box.disabled = nothingLeft;
  if (nothingLeft) {
    box.placeholder = t("groups.allTaken", "every category is in a group");
  }
}

async function loadGroups() {
  const groups = await api("/api/groups");
  $("groups-count").textContent = t("groups.count", `${groups.length} group(s)`, {
    n: groups.length,
  });
  offerOptions("known-groups", groups.map((entry) => entry.group));
  groupedCategories = groups.flatMap((entry) => entry.categories);
  offerUngrouped();
  fill($("groups-body"), groups, 3, t("groups.empty", "no groups yet"), (entry) => {
    const tr = element("tr");
    const members = element("td");
    // A chip each, with the × that takes the category out of the group —
    // the same gesture as everywhere else a chip means "one of these".
    const list = element("ul", "chips");
    for (const category of entry.categories) {
      list.append(
        chip(category, () =>
          guard(async () => {
            await send("/api/groups", { category });
            say(
              t("said.ungrouped", `${category} is out of ${entry.group}`, {
                name: category,
                group: entry.group,
              }),
            );
            await Promise.all([loadGroups(), refreshMeta()]);
          }),
        ),
      );
    }
    members.append(list);
    const actions = element("td", "right");
    const rename = element("button", "link", t("categories.rename", "rename"));
    rename.type = "button";
    rename.addEventListener("click", () => {
      const to = window.prompt(t("groups.renameTo", "Rename the group to:"), entry.group);
      if (!to || to.trim() === entry.group) {
        return;
      }
      guard(async () => {
        const done = await send("/api/groups/rename", { from: entry.group, to });
        say(
          t("said.renamedGroup", `renamed; ${done.budgets} budget(s) moved`, {
            n: done.moved,
            budgets: done.budgets,
          }),
        );
        await Promise.all([loadGroups(), refreshMeta()]);
      });
    });
    actions.append(rename);
    tr.append(element("td", null, entry.group), members, actions);
    return tr;
  });
}

function initGroups() {
  // The form has a button of its own, so picking a category means nothing on
  // its own — unlike the filter panel, where a chip reruns the query.
  groupCategories = pickerField("group-categories", "groups.pick", "Кафе, Рестораны…", () => {});

  $("group-form").addEventListener("submit", (event) => {
    event.preventDefault();
    // A category typed and not yet turned into a chip still counts, the way
    // it does in the filter panel.
    groupCategories.take();
    const categories = groupCategories.values.slice();
    const group = $("group-name").value.trim();
    if (!categories.length) {
      say(t("said.noCategories", "choose at least one category"), true);
      return;
    }
    guard(async () => {
      // One call each: `/api/groups` places one category, and placing several
      // is that decision repeated, not a different one.
      for (const category of categories) {
        await send("/api/groups", { category, group });
      }
      say(
        t("said.grouped", `${categories.length} category(ies) are in ${group}`, {
          n: categories.length,
          group,
        }),
      );
      $("group-form").reset();
      groupCategories.clear();
      await Promise.all([loadGroups(), refreshMeta()]);
    });
  });
}

function initBudget() {
  budget.month = thisMonth();
  // Its own field rather than one of `picked`: that map is the filter panel,
  // which is saved in the browser and cleared by Reset. This is a setting,
  // and lives in the database with the main currency.
  budgetExcluded = pickerField("budget-exclude", "none", "nothing", () =>
    guard(async () => {
      await send("/api/budget/exclude", {
        month: budget.month,
        categories: budgetExcluded.values.join("\n"),
      });
      await loadBudget();
    }),
  );
  $("month-back").addEventListener("click", () => stepMonth(-1));
  $("month-on").addEventListener("click", () => stepMonth(1));

  // How many months the chart covers. The month above is still its last, so
  // this only widens what is already on show.
  for (const chip of document.querySelectorAll("[data-span]")) {
    chip.addEventListener("click", () => {
      budget.span = Number(chip.dataset.span);
      for (const other of document.querySelectorAll("[data-span]")) {
        other.setAttribute("aria-pressed", String(other === chip));
      }
      guard(loadProfit);
    });
  }

  $("income-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const amount = $("budget-income").value.trim();
      await send("/api/budget/income", { month: budget.month, amount });
      say(
        amount
          ? t("said.expected", `expecting ${amount}`, { amount })
          : t("said.expectedNone", "no income expected this month"),
      );
      await loadBudget();
    });
  });

  $("budget-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const group = $("budget-group").value.trim();
      await send("/api/budget", {
        month: budget.month,
        group,
        amount: $("budget-amount").value.trim(),
      });
      say(t("said.planned", `planned ${group}`, { name: group }));
      $("budget-form").reset();
      await Promise.all([refreshMeta(), loadBudget()]);
    });
  });

  $("budget-copy").addEventListener("click", () =>
    guard(async () => {
      await send("/api/budget/copy", { month: budget.month });
      say(t("said.copied", "copied last month's plan"));
      await loadBudget();
    }),
  );
}

/* ---------- the period ---------- */

/*
 * One field rather than two boxes: a period is one thing, and nobody thinks of
 * it as a pair of dates. Presets for the periods people actually ask for, and a
 * two-month calendar for the rest — first click sets the start, second the end.
 *
 * The dates themselves live in two hidden inputs, so the form still carries
 * them, Reset still clears them and the server still reads `from` and `to`.
 */

const period = {
  /* First of the left-hand month on show. */
  month: null,
  /* The start, while the end is still to be chosen. */
  pending: null,
  /* Which pair of hidden inputs the calendar is editing just now. */
  field: null,
};

/*
 * The two places a period is picked: the filter panel, and the form that
 * reads exchange rates. One calendar serves both — a second copy of a
 * two-month grid with presets would be the same bugs twice — so it is told
 * which field it is editing when it opens.
 */
const PERIOD_FIELDS = {
  filters: {
    from: "from",
    to: "to",
    box: "period",
    /* A filter changed means the query runs again. */
    changed: () => applyFilters(),
    host: () => document.body,
  },
  rates: {
    from: "rates-from",
    to: "rates-to",
    box: "rates-period",
    /* Nothing: the form is submitted by its own button. */
    changed: () => {},
    /*
     * Inside the dialog, and this is load-bearing rather than tidy. A modal
     * dialog and a popover are both in the top layer, and a popover that is
     * not in the dialog's subtree loses to it: the calendar paints over the
     * dialog but every click lands on the dialog underneath, which
     * light-dismisses the calendar. Pressing a day did nothing at all until
     * the popover moved in here.
     */
    host: () => $("rates-dialog"),
  },
};

/* `YYYY-MM-DD`, which is what the two inputs and the server both hold. */
function isoDay(date) {
  const pad = (number) => String(number).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/* The day an ISO date names, read as local noon so no time zone can shift it. */
function fromIso(text) {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text || "");
  return parts ? new Date(Number(parts[1]), Number(parts[2]) - 1, Number(parts[3])) : null;
}

/* `DD/MM/YYYY`, which is how this program writes a date for a reader. */
function shownDay(text) {
  const [year, month, day] = text.split("-");
  return `${day}/${month}/${year}`;
}

function setPeriod(field, from, to) {
  $(field.from).value = from;
  $(field.to).value = to;
  const box = $(field.box);
  if (!from && !to) {
    box.textContent = t("period.all", "All time");
  } else if (from && to) {
    box.textContent = `${shownDay(from)} — ${shownDay(to)}`;
  } else {
    box.textContent = from
      ? t("period.since", `since ${shownDay(from)}`, { name: shownDay(from) })
      : t("period.until", `until ${shownDay(to)}`, { name: shownDay(to) });
  }
}

/* The periods worth one click, as [key, English, what they cover]. */
const PRESETS = [
  ["period.thisMonth", "This month", () => monthsAgo(0)],
  ["period.lastMonth", "Last month", () => monthsAgo(1)],
  ["period.last30", "Last 30 days", () => daysBack(29)],
  ["period.thisYear", "This year", () => thisYear()],
  ["period.all", "All time", () => ["", ""]],
];

function monthsAgo(count) {
  const now = new Date();
  const first = new Date(now.getFullYear(), now.getMonth() - count, 1);
  const last = new Date(now.getFullYear(), now.getMonth() - count + 1, 0);
  return [isoDay(first), isoDay(last)];
}

function daysBack(days) {
  const now = new Date();
  const first = new Date(now.getFullYear(), now.getMonth(), now.getDate() - days);
  return [isoDay(first), isoDay(now)];
}

function thisYear() {
  const now = new Date();
  return [isoDay(new Date(now.getFullYear(), 0, 1)), isoDay(now)];
}

/* Monday first: these statements are European, and so is the reader. */
function weekdayNames() {
  const format = new Intl.DateTimeFormat(LANGUAGE, { weekday: "short" });
  // 2026-01-05 is a Monday; seven days from it name the week in order.
  return Array.from({ length: 7 }, (unused, day) =>
    format.format(new Date(2026, 0, 5 + day)),
  );
}

/* Draw both months, the range so far shaded. */
function drawCalendar() {
  const from = fromIso($(period.field.from).value);
  const to = fromIso($(period.field.to).value);
  const start = period.pending || from;
  const end = period.pending ? null : to;

  const months = [0, 1].map(
    (ahead) => new Date(period.month.getFullYear(), period.month.getMonth() + ahead, 1),
  );
  $("period-months").textContent = months
    .map((month) =>
      new Intl.DateTimeFormat(LANGUAGE, { month: "long", year: "numeric" }).format(month),
    )
    .join(" · ");

  const today = isoDay(new Date());
  $("period-grids").replaceChildren(
    ...months.map((month) => {
      const grid = element("div", "period-grid");
      for (const name of weekdayNames()) {
        grid.append(element("span", "period-weekday", name));
      }
      // Monday is 0 here; `getDay()` calls Sunday 0, so Sunday is 6.
      const lead = (new Date(month.getFullYear(), month.getMonth(), 1).getDay() + 6) % 7;
      for (let blank = 0; blank < lead; blank += 1) {
        grid.append(element("span", "period-blank"));
      }
      const days = new Date(month.getFullYear(), month.getMonth() + 1, 0).getDate();
      for (let day = 1; day <= days; day += 1) {
        const date = new Date(month.getFullYear(), month.getMonth(), day);
        const iso = isoDay(date);
        const classes = ["period-day"];
        if (iso === today) classes.push("is-today");
        if (start && iso === isoDay(start)) classes.push("is-edge");
        if (end && iso === isoDay(end)) classes.push("is-edge");
        if (start && end && date > start && date < end) classes.push("is-inside");
        const cell = element("button", classes.join(" "), String(day));
        cell.type = "button";
        cell.addEventListener("click", () => chooseDay(date));
        grid.append(cell);
      }
      return grid;
    }),
  );
}

/* First click starts the period, second finishes it. */
function chooseDay(date) {
  const field = period.field;
  if (!period.pending) {
    period.pending = date;
    setPeriod(field, isoDay(date), "");
    drawCalendar();
    return;
  }
  // Picked backwards is still a period; the earlier day is the start.
  const [first, last] = [period.pending, date].sort((left, right) => left - right);
  period.pending = null;
  setPeriod(field, isoDay(first), isoDay(last));
  hideFloating($("period-pop"));
  field.changed();
}

function initPeriod() {
  for (const field of Object.values(PERIOD_FIELDS)) {
    setPeriod(field, "", "");
  }
  $("period-presets").replaceChildren(
    ...PRESETS.map(([key, english, range]) => {
      const button = element("button", "period-preset", t(key, english));
      button.type = "button";
      button.addEventListener("click", () => {
        const [from, to] = range();
        const field = period.field;
        period.pending = null;
        setPeriod(field, from, to);
        hideFloating($("period-pop"));
        field.changed();
      });
      return button;
    }),
  );

  const step = (months) => {
    period.month = new Date(
      period.month.getFullYear(),
      period.month.getMonth() + months,
      1,
    );
    drawCalendar();
  };
  $("period-back").addEventListener("click", () => step(-1));
  $("period-on").addEventListener("click", () => step(1));

  for (const field of Object.values(PERIOD_FIELDS)) {
    $(field.box).addEventListener("click", () => {
      const pop = $("period-pop");
      const open = pop.classList.contains("is-open");
      // Closed before anything else: moving a popover that is open takes it
      // out of the top layer and leaves it neither shown nor dismissed.
      if (open) {
        hideFloating(pop);
      }
      if (open && period.field === field) {
        return;
      }
      period.field = field;
      pop.remove();
      field.host().append(pop);
      // Open on the month the period starts in, or on this one.
      const from = fromIso($(field.from).value);
      period.pending = null;
      period.month = new Date(
        (from || new Date()).getFullYear(),
        (from || new Date()).getMonth(),
        1,
      );
      drawCalendar();
      showFloating(pop, $(field.box).getBoundingClientRect());
    });
  }
}

function initFilters() {
  for (const name of ["category", "group", "currency", "source"]) {
    picked[name] = pickerField(name);
  }
  // An empty exclusion leaves nothing out, which is not the same "any".
  picked["exclude-category"] = pickerField("exclude-category", "none", "nothing");
  excludedDescriptions = chipField("exclude-description", "excluded-descriptions");
  initPeriod();
  // A direction is one click and means one thing, so it takes effect at once.
  for (const choice of document.querySelectorAll('#filters input[name="kind"]')) {
    choice.addEventListener("change", applyFilters);
  }
}

/* ---------- rendering helpers ---------- */

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
}

function moneyCell(money, colour = true) {
  const cell = element("td", "num");
  const sign = money.minor < 0 ? "expense" : "income";
  const amount = element("span", colour ? sign : null, money.text);
  cell.append(amount, element("span", "code", money.currency));
  return cell;
}

/* ---------- the category of a row ---------- */

/*
 * A category is normally the decision this program keeps about a *merchant*:
 * saving one here writes the rule for the description, which is what the
 * import question and `bms rules set` write too.
 *
 * Pinning is the exception, and the reason it exists is the transfer that
 * breaks the rule: the same friend, the same empty description, money returned
 * one week and paid for a service the next. A pinned row keeps the category it
 * was given and no rule touches it again — though renaming that category still
 * moves it, because that is the same category under a new name.
 *
 * The editor is one floating form shared by every row. Editing inside the cell
 * would widen the column and shift the whole table under the reader's hands.
 */

const POPOVER = typeof HTMLElement.prototype.showPopover === "function";

/* The row being edited. */
const editing = { row: null };

function categoryCell(row) {
  const cell = element("td");
  cell.append(categoryButton(row));
  return cell;
}

function categoryButton(row) {
  const classes = ["tag"];
  if (!row.category) classes.push("tag--none");
  if (row.pinned) classes.push("tag--by-hand");
  const button = element(
    "button",
    classes.join(" "),
    row.category || t("unreviewed", "unreviewed"),
  );
  button.type = "button";
  button.title = row.pinned
    ? t("byHand.title", "changed by hand — no rule will change it back")
    : t("editor.open", `change the category of "${row.description}"`, {
        name: row.description,
      });
  button.addEventListener("click", () => openEditor(row, button));
  return button;
}

function openEditor(row, anchor) {
  const form = $("category-editor");
  editing.row = row;

  $("editor-description").textContent = row.description;
  $("editor-merchant").textContent = t(
    "editor.forMerchant",
    `as a rule for "${row.description}"`,
    { name: row.description },
  );
  $("editor-only").textContent = t("editor.thisRow", "for this row only");
  $("editor-cancel").textContent = t("editor.cancel", "cancel");
  const release = $("editor-release");
  release.hidden = !row.pinned;
  release.textContent = t("editor.release", "back to the rules");

  const input = $("editor-input");
  input.value = row.category || "";

  showFloating(form, anchor.getBoundingClientRect(), () => {
    editing.row = null;
  });

  input.focus();
  input.select();
}

/* Put a panel under whatever was clicked, or above it when the window ends
   first, and never off any edge. */
function place(form, spot) {
  const margin = 8;
  const gap = 6;
  const size = form.getBoundingClientRect();

  const below = spot.bottom + gap;
  const above = spot.top - size.height - gap;
  const fitsBelow = below + size.height <= window.innerHeight - margin;
  const top = fitsBelow || above < margin ? below : above;

  form.style.top = `${Math.max(
    margin,
    Math.min(top, window.innerHeight - size.height - margin),
  )}px`;
  form.style.left = `${Math.max(
    margin,
    Math.min(spot.left, window.innerWidth - size.width - margin),
  )}px`;
}

/*
 * Put a panel in the top layer at `spot`, and take it away again.
 *
 * Shared by the category editor and the period: both have to float over a
 * scrolling table without being clipped by it, and both want Escape and a
 * click outside to mean "never mind". `popover` gives all of that; where it is
 * missing, the listeners below do the same by hand.
 *
 * Shown before it is placed, always: a panel that is still `display: none`
 * measures zero, and `place` needs its height to know whether to open below
 * the anchor or flip above it.
 */
const dismissals = new WeakMap();

function showFloating(node, spot, onClose) {
  node.classList.add("is-open");
  if (POPOVER) {
    if (!node.matches(":popover-open")) {
      node.showPopover();
    }
  } else {
    const dismiss = (event) => {
      const outside =
        event.type === "keydown" ? event.key === "Escape" : !node.contains(event.target);
      if (outside) {
        hideFloating(node);
      }
    };
    document.addEventListener("pointerdown", dismiss, true);
    document.addEventListener("keydown", dismiss, true);
    dismissals.set(node, { dismiss, onClose });
  }
  place(node, spot);
}

function hideFloating(node) {
  node.classList.remove("is-open");
  const held = dismissals.get(node);
  if (POPOVER) {
    if (node.matches(":popover-open")) {
      node.hidePopover();
    }
    return;
  }
  if (held) {
    document.removeEventListener("pointerdown", held.dismiss, true);
    document.removeEventListener("keydown", held.dismiss, true);
    dismissals.delete(node);
    if (held.onClose) {
      held.onClose();
    }
  }
}

function closeEditor() {
  hideFloating($("category-editor"));
  editing.row = null;
}

/* Save what the editor holds: as the rule for the merchant, or for this row. */
function saveCategory(pin) {
  const row = editing.row;
  const category = $("editor-input").value.trim();
  if (!row || !category || (category === row.category && !pin)) {
    closeEditor();
    return;
  }
  closeEditor();
  guard(async () => {
    if (pin) {
      const pinned = await send("/api/transactions/category", {
        fingerprint: row.fingerprint,
        category,
      });
      say(
        t(
          "said.byHand",
          `this row is ${pinned.category}, changed by hand; no rule will change it back`,
          { category: pinned.category },
        ),
      );
    } else {
      const change = await send("/api/rules", {
        description: row.description,
        category,
      });
      say(
        t(
          "said.rule",
          `"${change.rule.description}" → ${change.rule.category}` +
            ` (${change.updated} stored transaction(s) updated)`,
          {
            name: change.rule.description,
            category: change.rule.category,
            n: change.updated,
          },
        ),
      );
    }
    await Promise.all([loadTransactions(), refreshMeta()]);
  });
}

function initEditor() {
  const form = $("category-editor");
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    saveCategory(false);
  });
  $("editor-only").addEventListener("click", () => saveCategory(true));
  $("editor-cancel").addEventListener("click", closeEditor);
  $("editor-release").addEventListener("click", () => {
    const row = editing.row;
    closeEditor();
    guard(async () => {
      await send("/api/transactions/category", { fingerprint: row.fingerprint });
      say(t("said.released", "the rules decide this row again"));
      await loadTransactions();
    });
  });
  // The browser closes an `auto` popover by itself; the class has to follow.
  form.addEventListener("toggle", (event) => {
    if (event.newState === "closed") {
      form.classList.remove("is-open");
      editing.row = null;
    }
  });
}

function emptyRow(table, columns, message) {
  const row = element("tr");
  const cell = element("td", "empty", message);
  cell.colSpan = columns;
  row.append(cell);
  table.append(row);
}

function fill(body, rows, columns, message, render) {
  body.replaceChildren();
  if (!rows.length) {
    emptyRow(body, columns, message);
    return;
  }
  const fragment = document.createDocumentFragment();
  rows.forEach((row) => fragment.append(render(row)));
  body.append(fragment);
}

/* ---------- transactions ---------- */

async function loadTransactions() {
  const rows = await api(`/api/transactions?${filterQuery()}`);
  $("transactions-count").textContent = t("rows", `${rows.length} row(s)`, {
    n: rows.length,
  });
  fill($("transactions-body"), rows, 7, t("empty.rows", "nothing matched these filters"), (row) => {
    const tr = element("tr");
    const when = element("td", "stamp", row.occurred_at.slice(0, 16));
    if (row.booked_at) {
      when.title = `booked ${row.booked_at}`;
    }
    const description = element("td", "desc", row.description);
    if (row.operation_type) {
      description.title = row.operation_type;
    }
    tr.append(
      when,
      categoryCell(row),
      description,
      element("td", "stamp", row.source),
      moneyCell(row.amount),
    );
    tr.append(
      row.original ? moneyCell(row.original, false) : element("td", "num", "—"),
      editCell(row),
    );
    return tr;
  });
}

/* ---------- report ---------- */

function totalCard(total) {
  const card = element("dl", "total");
  card.append(element("dt", null, total.currency));
  const net = element("dd", total.net.minor < 0 ? "expense" : "income", total.net.text);
  card.append(net);
  const income = element("div", "line");
  income.append(
    element("span", null, t("report.in", "in")),
    element("span", null, total.income.text),
  );
  const expense = element("div", "line");
  expense.append(
    element("span", null, t("report.out", "out")),
    element("span", null, total.expense.text),
  );
  const count = element("div", "line");
  count.append(
    element("span", null, t("report.rows", "rows")),
    element("span", null, String(total.count)),
  );
  card.append(income, expense, count);
  return card;
}

/* The whole report in one currency, which is always an estimate.
 *
 * Marked as one in three ways, because a figure like this is easy to mistake
 * for a fact: the heading carries the approximately sign, the rates' own day
 * is named in brackets whenever it is not the last day of the period, and any
 * currency no rate covered is named outright rather than quietly left out. */
function approximateCard(approximate, site) {
  const card = element("dl", "total total--approximate");
  const heading = element(
    "dt",
    null,
    t("report.totalIn", `Total in ${approximate.currency}`, { currency: approximate.currency }),
  );
  // The day in brackets only when it is not the period's own last day: when
  // it is, the figure is as of the period end and there is nothing to say.
  if (!approximate.exact) {
    heading.append(element("small", null, ` (${approximate.on})`));
  }
  card.append(heading);
  card.append(
    element(
      "dd",
      approximate.net.minor < 0 ? "expense" : "income",
      `≈ ${approximate.net.text}`,
    ),
  );
  const line = (label, value) => {
    const row = element("div", "line");
    row.append(element("span", null, label), element("span", null, value));
    return row;
  };
  card.append(
    line(t("report.in", "in"), `≈ ${approximate.income.text}`),
    line(t("report.out", "out"), `≈ ${approximate.expense.text}`),
  );
  if (approximate.missing.length) {
    card.append(
      element(
        "p",
        "total-note",
        t("report.missing", `no rate for ${approximate.missing.join(", ")}`, {
          currencies: approximate.missing.join(", "),
        }),
      ),
    );
  }
  card.title = t("report.approximateHint", `converted at rates from ${site || "the rates you loaded"}`, {
    site: site || "",
  });
  return card;
}

async function loadReport() {
  const params = filterQuery();
  params.set("group_by", state.groupBy);
  const report = await api(`/api/summary?${params}`);
  $("report-dimension").textContent = t(`dimension.${report.group_by}`, report.group_by);
  const cards = report.totals.map(totalCard);
  if (report.approximate) {
    cards.push(approximateCard(report.approximate, state.rateSite));
  }
  $("report-totals").replaceChildren(...cards);

  const body = $("report-body");
  body.replaceChildren();
  if (!report.rows.length) {
    emptyRow(body, REPORT_COLUMNS, t("empty.rows", "nothing matched these filters"));
    $("report-converted").hidden = true;
    return;
  }

  // A share is a share of its own currency. The largest expense in the whole
  // report would make every euro row a sliver beside a dong one, which says
  // nothing about either.
  const widest = {};
  for (const row of report.rows) {
    widest[row.currency] = Math.max(widest[row.currency] || 0, row.expense.minor);
  }

  // The rows arrive one currency at a time, so a heading per currency is a
  // heading wherever the currency changes.
  const fragment = document.createDocumentFragment();
  let currency = null;
  for (const row of report.rows) {
    if (row.currency !== currency) {
      currency = row.currency;
      fragment.append(currencyHead(currency));
    }
    fragment.append(reportRow(row, widest[currency]));
  }
  body.append(fragment);
  showConverted(report);
}

/* Every row of the report in the main currency, under the exact tables.
   Hidden when there is no main currency or no rate to do it with: an empty
   approximate table says less than no table at all. */
function showConverted(report) {
  const section = $("report-converted");
  if (!report.converted.length) {
    section.hidden = true;
    return;
  }
  section.hidden = false;
  $("converted-currency").textContent = report.approximate
    ? report.approximate.currency
    : state.mainCurrency || "";
  $("converted-dimension").textContent = t(
    `dimension.${report.group_by}`,
    report.group_by,
  );
  // The same day, and the same silence when it is the period's own end, as
  // the approximate total card: they are converted at one moment or neither.
  $("converted-on").textContent =
    report.approximate && !report.approximate.exact ? ` (${report.approximate.on})` : "";

  // One currency now, so one scale: this is the ranking the per-currency
  // tables cannot show, and it is the whole reason the table exists.
  const widest = report.converted.reduce(
    (most, row) => Math.max(most, row.expense.minor),
    0,
  );
  const body = $("converted-body");
  body.replaceChildren(...report.converted.map((row) => convertedRow(row, widest)));
}

/* One converted group. Every figure carries ≈, and a row short of a currency
   says which, because a figure missing a currency is not that figure. */
function convertedRow(row, widest) {
  const tr = element("tr");
  const name = element("td");
  name.append(document.createTextNode(groupName(row.group)));
  if (row.missing.length) {
    name.append(
      element(
        "small",
        "missing",
        ` ${t("report.missing", `no rate for ${row.missing.join(", ")}`, {
          currencies: row.missing.join(", "),
        })}`,
      ),
    );
  }
  const approx = (money, colour = true) => {
    const cell = element("td", colour && money.minor < 0 ? "num expense" : "num");
    cell.textContent = `≈ ${money.text}`;
    return cell;
  };
  tr.append(
    name,
    approx(row.income, false),
    approx(row.expense, false),
    approx(row.net),
    element("td", "num", String(row.count)),
  );
  const share = element("td", "share");
  if (widest > 0 && row.expense.minor > 0) {
    const bar = element("span", "bar");
    bar.style.width = `${Math.max(2, (row.expense.minor / widest) * 100)}%`;
    bar.title = `≈ ${row.expense.text}`;
    share.append(bar);
  }
  tr.append(share);
  return tr;
}

/* The heading that opens one currency's half of a report. */
function currencyHead(currency) {
  const tr = element("tr", "group-head");
  const cell = element("th", null, currency);
  cell.colSpan = REPORT_COLUMNS;
  cell.scope = "colgroup";
  tr.append(cell);
  return tr;
}

/* One group of the report, with its share of what that currency bought. */
function reportRow(row, widest) {
  const tr = element("tr");
  tr.append(
    // The currency is the heading above and the code beside every figure; a
    // column of its own would be the third time of asking.
    element("td", null, groupName(row.group)),
    moneyCell(row.income, false),
    moneyCell(row.expense, false),
    moneyCell(row.net),
    element("td", "num", String(row.count)),
  );
  const share = element("td", "share");
  if (widest > 0 && row.expense.minor > 0) {
    const bar = element("span", "bar");
    bar.style.width = `${Math.max(2, (row.expense.minor / widest) * 100)}%`;
    bar.title = `${row.expense.text} ${row.currency}`;
    share.append(bar);
  }
  tr.append(share);
  return tr;
}

/* ---------- rules ---------- */

/* Try the rule in the form against the stored history, and show what saving
   it would do. Nothing is written: this is the same question `Save rule`
   answers, asked without committing to the answer. */
async function previewRule() {
  const section = $("rule-preview");
  const description = $("rule-description").value.trim();
  if (!description) {
    say(t("said.nothingToTest", "type a description or a condition first"), true);
    return;
  }
  let preview;
  try {
    preview = await send("/api/rules/preview", {
      description,
      // A test needs no category to be useful — "what does this catch" is
      // the question — but the server wants one, and this is the one the
      // rule would assign anyway.
      category: $("rule-category").value.trim() || PREVIEW_CATEGORY,
      condition: $("rule-condition").checked,
    });
  } catch (error) {
    // Shown here rather than only in the corner: a sentence that does not
    // read is the answer to the question just asked, and belongs under it.
    section.hidden = false;
    $("preview-count").textContent = "";
    $("preview-body").replaceChildren();
    const note = $("preview-note");
    note.hidden = false;
    note.className = "note preview-bad";
    note.textContent = error.message;
    return;
  }
  section.hidden = false;
  $("preview-note").hidden = true;
  $("preview-count").textContent = t(
    "preview.count",
    `${preview.matched} match · ${preview.moving} would move`,
    { n: preview.matched, moving: preview.moving },
  );
  const note = $("preview-note");
  if (preview.meant_a_condition) {
    // A sentence tried as a description finds nothing and says nothing about
    // why. This is the likeliest why, so it is said rather than left to be
    // worked out.
    note.hidden = false;
    note.className = "note preview-hint";
    note.textContent = t(
      "preview.notTicked",
      "This reads as a condition, but it was tried as a plain description. " +
        'Tick "This is a condition" above and test again.',
    );
  } else if (preview.matched !== preview.moving) {
    // The gap between the two numbers is the thing worth explaining: a rule
    // can be true of a hundred rows and move three, because a stricter rule's
    // rows stay that rule's.
    note.hidden = false;
    note.className = "note";
    note.textContent = t(
      "preview.kept",
      `${preview.matched - preview.moving} of them stay where they are: ` +
        `a stricter rule decided them, they are already in this category, ` +
        `or they were changed by hand.`,
      { n: preview.matched - preview.moving },
    );
  }

  const body = $("preview-body");
  // Cleared first: `emptyRow` appends, so without this every press of Test
  // leaves another "nothing matches" behind the last one.
  body.replaceChildren();
  if (!preview.rows.length) {
    emptyRow(
      body,
      5,
      preview.rule.matching === "condition"
        ? t("preview.emptyCondition", "no transaction matches this condition")
        : t("preview.emptyLiteral", "no transaction has exactly this description"),
    );
    return;
  }
  const would = preview.rule.category;
  body.replaceChildren(
    ...preview.rows.map((row) => previewRow(row, would)),
    ...(preview.truncated ? [moreRow(preview.matched - preview.rows.length)] : []),
  );
}

/* One row a rule would match, and what it would become. */
function previewRow(row, would) {
  const transaction = row.transaction;
  const tr = element("tr", row.would_move ? null : "is-kept");
  // The same `.tag` the ledger dresses a category in, so a category looks
  // like a category wherever it is read; not a button, because nothing here
  // is editable yet.
  const now = element("td");
  now.append(
    transaction.category
      ? element("span", "tag", transaction.category)
      : element("span", "tag tag--none", t("unreviewed", "unreviewed")),
  );
  const next = element("td");
  next.append(
    row.would_move
      ? element("span", "tag tag--new", would)
      : element("span", "muted", t("preview.unchanged", "stays as it is")),
  );
  tr.append(
    element("td", "stamp", transaction.occurred_at.slice(0, 10)),
    element("td", "desc", transaction.description),
    moneyCell(transaction.amount),
    now,
    next,
  );
  return tr;
}

/* The tail of a long preview, said rather than silently cut off. */
function moreRow(rest) {
  const tr = element("tr");
  const cell = element("td", "muted", t("preview.more", `and ${rest} more`, { n: rest }));
  cell.colSpan = 5;
  tr.append(cell);
  return tr;
}

async function loadRules() {
  const rules = await api("/api/rules");
  $("rules-count").textContent = t("rules.count", `${rules.length} rule(s)`, {
    n: rules.length,
  });
  fill($("rules-body"), rules, 4, t("empty.rules", "no rules yet"), (rule) => {
    const tr = element("tr");
    const matching = element("td");
    matching.append(
      element(
        "span",
        rule.matching === "condition" ? "tag tag--condition" : "tag",
        t(`matching.${rule.matching}`, rule.matching),
      ),
    );
    const actions = element("td", "right");
    const forget = element("button", "link", t("forget", "forget"));
    forget.type = "button";
    forget.addEventListener("click", () =>
      guard(async () => {
        await send("/api/rules/remove", {
          description: rule.description,
          condition: rule.matching === "condition",
        });
        say(t("said.forgot", `forgot "${rule.description}"`, { name: rule.description }));
        await loadRules();
      }),
    );
    actions.append(forget);
    tr.append(
      element("td", "mono", rule.description),
      element("td", null, rule.category),
      matching,
      actions,
    );
    return tr;
  });
}

/* ---------- categories ---------- */

async function loadCategories() {
  const report = await api("/api/categories");
  $("categories-count").textContent = t(
    "categories.count",
    `${report.categories.length} approved, ${report.unreviewed.length} waiting`,
    { n: report.categories.length, n2: report.unreviewed.length },
  );

  fill($("categories-body"), report.categories, 4, t("empty.categories", "nothing approved yet"), (entry) => {
    const tr = element("tr");
    const actions = element("td", "right");
    const forget = element("button", "link", t("forget", "forget"));
    forget.type = "button";
    forget.addEventListener("click", () =>
      guard(async () => {
        const answer = await send("/api/categories/remove", { name: entry.name });
        say(removalSaid(answer));
        await Promise.all([loadCategories(), refreshMeta()]);
      }),
    );
    actions.append(forget);
    tr.append(
      element("td", null, entry.name),
      element("td", "num", String(entry.transactions)),
      element("td", "num", String(entry.labels)),
      actions,
    );
    return tr;
  });

  fill($("unreviewed-body"), report.unreviewed, 3, t("empty.unreviewed", "every label is decided"), (group) => {
    const tr = element("tr");
    const label = element("td");
    const button = element("button", "link", group.label);
    button.type = "button";
    button.title = "put this label in the rename box";
    button.addEventListener("click", () => {
      $("rename-from").value = group.label;
      $("rename-to").focus();
    });
    label.append(button);
    tr.append(
      label,
      element("td", "stamp", group.spellings.slice(1).join(", ") || "—"),
      element("td", "num", String(group.transactions)),
    );
    return tr;
  });
}

/* ---------- importing and exporting ---------- */

function importReport(report) {
  const box = $("import-report");
  box.replaceChildren();
  const section = (title, lines) => {
    if (!lines.length) return;
    box.append(element("h3", null, title));
    const list = element("ul");
    lines.forEach((line) => list.append(element("li", null, line)));
    box.append(list);
  };

  box.append(
    element("h3", null, t("report.result", "result")),
    element(
      "p",
      null,
      t("said.imported", report.message, {
        n: report.inserted,
        n2: report.duplicates,
      }),
    ),
  );
  section(
    t("report.files", "files"),
    report.files.map((file) =>
      file.error
        ? `${file.name}: ${file.error}`
        : t(
            "report.parsed",
            `${file.name}: ${file.parsed} parsed, ${file.skipped.length} skipped`,
            { name: file.name, n: file.parsed, n2: file.skipped.length },
          ),
    ),
  );
  section(t("report.skipped", "records skipped"), report.files.flatMap((file) => file.skipped));
  section(t("report.unresolved", "descriptions with no category yet"), report.unresolved);
  section(t("report.unreviewed", "bank labels waiting for review"), report.unreviewed);
  if (report.unreviewed.length) {
    // Right after an import is when a person knows what the labels mean, so
    // the walk is offered here — offered, not started.
    const start = element("button", "primary", t("review.start", "Sort these out"));
    start.type = "button";
    start.addEventListener("click", () => {
      $("import-dialog").close();
      startReview();
    });
    box.append(start);
  }
  box.hidden = false;
}

function initImportExport() {
  $("download").addEventListener("click", () => {
    // The server answers with an attachment, so the page stays put.
    window.location.href = `/api/transactions.csv?${filterQuery()}`;
    say(t("said.exporting", "exporting the rows these filters select"));
  });

  const dialog = $("import-dialog");
  $("open-import").addEventListener("click", () => {
    $("import-report").hidden = true;
    dialog.showModal();
  });
  $("import-close").addEventListener("click", () => dialog.close());

  $("import-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const chosen = $("import-files").files;
    if (!chosen.length) {
      return;
    }
    const body = new FormData();
    body.set("source", $("import-source").value);
    for (const file of chosen) {
      body.append("files", file);
    }

    const run = $("import-run");
    run.disabled = true;
    run.textContent = "Importing…";
    guard(async () => {
      try {
        const report = await api("/api/import", { method: "POST", body });
        importReport(report);
        say(
          t("said.imported", report.message, {
            n: report.inserted,
            n2: report.duplicates,
          }),
        );
        await Promise.all([refreshMeta(), LOADERS[state.view]()]);
      } finally {
        run.disabled = false;
        run.textContent = "Import";
      }
    });
  });
}

/* ---------- adding, correcting and removing a row by hand ---------- */

/*
 * One form in two moods. Adding and correcting ask the same seven questions, so
 * they are the same dialog: what changes is the title, the note, the word on the
 * button and whether Delete is there.
 *
 * Only a row somebody typed is offered either. A row from a statement is the
 * bank's record of what happened; correcting it would change its fingerprint,
 * and the next import of that statement would write the original back as a
 * second row. The server refuses it as well — the page not offering it is the
 * courtesy, not the guard.
 */

const entry = {
  /* The row being corrected, or nothing while a row is being added. */
  editing: null,
  /* The words the markup came with, already translated, for adding. */
  adding: {},
};

/* The ledger's last cell: a way in for a row that is ours to change. */
function editCell(row) {
  const cell = element("td", "right");
  if (!row.manual) {
    return cell;
  }
  const edit = element("button", "link", t("edit", "edit"));
  edit.type = "button";
  edit.title = t("entry.editTitle", "correct or remove this row");
  edit.addEventListener("click", () => openEntry(row));
  cell.append(edit);
  return cell;
}

/* Show the form: filled in from `row`, or empty for a new transaction. */
function openEntry(row) {
  entry.editing = row;
  $("entry-title").textContent = row
    ? t("entry.changeTitle", "Correct a transaction")
    : entry.adding.title;
  $("entry-note").textContent = row
    ? t(
        "entry.changeNote",
        "This row is yours, so all of it can be corrected — or removed. The amount is always" +
          " positive; whether it came in or went out is the choice beside it. A row from a" +
          " statement cannot be changed this way: it is what the bank recorded, and importing" +
          " that statement again would bring the old row back.",
      )
    : entry.adding.note;
  $("entry-save").textContent = row ? t("entry.saveChange", "Save") : entry.adding.save;
  $("entry-delete").hidden = !row;

  if (row) {
    $("entry-date").value = row.occurred_at.slice(0, 10);
    $("entry-source").value = row.source;
    $("entry-description").value = row.description;
    $("entry-category").value = row.category || "";
    // The form asks for a positive figure; the direction carries the sign.
    $("entry-amount").value = row.amount.text.replace("-", "");
    $("entry-currency").value = row.amount.currency;
    for (const choice of document.querySelectorAll('#entry-form input[name="entry-kind"]')) {
      choice.checked = choice.value === row.kind;
    }
  } else if (!$("entry-date").value) {
    // Today is the likeliest answer, and the only one worth filling in.
    $("entry-date").value = new Date().toISOString().slice(0, 10);
  }
  $("entry-dialog").showModal();
}

/* What the form holds, in the shape both the add and the edit route read. */
function typedEntry() {
  return {
    date: $("entry-date").value,
    source: $("entry-source").value,
    description: $("entry-description").value,
    category: $("entry-category").value,
    kind: document.querySelector('#entry-form input[name="entry-kind"]:checked').value,
    amount: $("entry-amount").value,
    currency: $("entry-currency").value,
  };
}

/* What a row is called in a sentence about it. */
const named = (row) => ({
  name: row.description,
  amount: `${row.amount.text} ${row.amount.currency}`,
});

/* Read exchange rates in, after asking.
 *
 * The one thing this program sends anywhere, so the question names the site
 * and the day before anything leaves the machine. The day is the end of the
 * period the filters currently show, because that is the day the report will
 * want a rate for; with no end date set, today. */
function initRates() {
  const dialog = $("rates-dialog");
  // Its own field rather than one of `picked`: that map is the filter panel,
  // which is saved between visits and cleared by Reset, and this is neither.
  ratesCurrencies = pickerField("rates-currency", "rates.pick", "pick at least two", () => {});

  $("load-rates").addEventListener("click", () => {
    if (!state.mainCurrency) {
      say(t("said.noCurrency", "choose a main currency in Settings"));
      return;
    }
    // The site is named before the form can be submitted, because submitting
    // it is what sends something. The period starts as the one being looked
    // at, which is the period whose rates a report will ask for.
    $("rates-note").textContent = t(
      "rates.note",
      `One reading a week over the period, and its last day, from ${state.rateSite}.` +
        ` A currency code and a date are all that leave this computer.`,
      { site: state.rateSite },
    );
    // Both ends named, always: a half-open period would read as "everything
    // up to here" while actually reading one day, and the form must say what
    // it is about to do. With no period filtered, that is today alone.
    const today = isoDay(new Date());
    const to = $("to").value || today;
    setPeriod(PERIOD_FIELDS.rates, $("from").value || to, to);
    $("rates-report").hidden = true;
    dialog.showModal();
  });

  $("rates-close").addEventListener("click", () => dialog.close());
  // The calendar is moved in here while this form uses it, so it has to be
  // let go of again: left inside a closed dialog it is a popover nobody can
  // reach, and the filter panel would open an empty space.
  dialog.addEventListener("close", () => {
    const pop = $("period-pop");
    hideFloating(pop);
    pop.remove();
    document.body.append(pop);
    period.field = PERIOD_FIELDS.filters;
  });
  $("rates-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const field = ratesCurrencies;
    field.take();
    if (field.values.length < 2) {
      say(t("said.twoCurrencies", "name at least two currencies"));
      return;
    }
    const body = {
      from: $("rates-from").value || undefined,
      to: $("rates-to").value || undefined,
      currencies: field.values.join("\n"),
    };
    const button = $("rates-run");
    button.setAttribute("aria-busy", "true");
    button.disabled = true;
    guard(async () => {
      try {
        const load = await send("/api/rates", body);
        const report = $("rates-report");
        report.replaceChildren(
          element(
            "p",
            null,
            t("said.rates", `${load.stored} rates over ${load.days} day(s), to ${load.base}`, {
              stored: String(load.stored),
              days: String(load.days),
              base: load.base,
            }),
          ),
        );
        if (load.skipped) {
          report.append(
            element(
              "p",
              "muted",
              t("rates.skipped", `${load.skipped} day(s) the site had nothing for`, {
                skipped: String(load.skipped),
              }),
            ),
          );
        }
        report.hidden = false;
        if (state.view === "report") {
          await loadReport();
        }
      } finally {
        button.removeAttribute("aria-busy");
        button.disabled = false;
      }
    });
  });

  initSettings();
}

function initSettings() {
  const dialog = $("settings-dialog");
  // The dialog has a Save button, so picking a group means nothing on its
  // own — as on the rates form.
  incomeGroups = pickerField("income-groups", "none", "none", () => {});
  $("open-settings").addEventListener("click", () => dialog.showModal());
  $("settings-close").addEventListener("click", () => dialog.close());
  $("settings-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      incomeGroups.take();
      await send("/api/settings", {
        main_currency: $("settings-currency").value.trim() || null,
        income_groups: incomeGroups.values.join("\n"),
      });
      dialog.close();
      await refreshMeta();
      say(
        state.mainCurrency
          ? t("said.totalIn", `the main currency is ${state.mainCurrency}`, {
              currency: state.mainCurrency,
            })
          : t("said.totalInNone", "no main currency is chosen"),
      );
      if (state.view === "report") {
        await loadReport();
      }
      if (state.view === "budget") {
        await loadBudget();
      }
    });
  });
}

function initEntry() {
  $("backup").addEventListener("click", () =>
    guard(async () => {
      const written = await send("/api/backup", {});
      say(t("said.backed", `saved ${written.name}`, { name: written.name }));
    }),
  );

  const dialog = $("entry-dialog");
  entry.adding = {
    title: $("entry-title").textContent,
    note: $("entry-note").textContent,
    save: $("entry-save").textContent,
  };
  $("open-entry").addEventListener("click", () => openEntry(null));
  $("entry-close").addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => {
    if (entry.editing) {
      // The next row added should not arrive wearing the corrected one's
      // description and amount; the bank and the currency are kept on purpose.
      $("entry-description").value = "";
      $("entry-amount").value = "";
      entry.editing = null;
    }
  });

  $("entry-delete").addEventListener("click", () => {
    const row = entry.editing;
    const words = named(row);
    if (
      !window.confirm(
        t("entry.confirm", `Remove "${words.name}" (${words.amount})? This cannot be undone.`, words),
      )
    ) {
      return;
    }
    guard(async () => {
      const gone = await api(`/api/transactions/${row.fingerprint}`, { method: "DELETE" });
      dialog.close();
      say(t("said.removedRow", `removed ${words.name} (${words.amount})`, named(gone)));
      await Promise.all([refreshMeta(), LOADERS[state.view]()]);
    });
  });

  $("entry-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const row = entry.editing;
    guard(async () => {
      if (row) {
        const changed = await api(`/api/transactions/${row.fingerprint}`, {
          method: "PUT",
          body: JSON.stringify(typedEntry()),
        });
        dialog.close();
        say(
          t(
            "said.changed",
            `changed ${changed.description}: ${changed.amount.text} ${changed.amount.currency}`,
            named(changed),
          ),
        );
      } else {
        const added = await send("/api/transactions/manual", typedEntry());
        say(
          t(
            "said.added",
            `added ${added.description}: ${added.amount.text} ${added.amount.currency}`,
            named(added),
          ),
        );
        // The bank and the currency are usually the same for a run of these, so
        // only what changes row to row is cleared.
        $("entry-description").value = "";
        $("entry-amount").value = "";
        $("entry-amount").focus();
      }
      await Promise.all([refreshMeta(), LOADERS[state.view]()]);
    });
  });
}

/* ---------- sorting out the banks' labels ---------- */

/*
 * The walk `bms categories normalize` runs at a terminal, asked one label at a
 * time. One at a time rather than a page of boxes because the decision is per
 * label and a wall of fields is a form nobody finishes — and because a label
 * that means several things needs a second round of questions, which a table
 * has nowhere to put.
 *
 * Nothing new is asked of the server for it. Keeping a label and moving it into
 * a category are both `POST /api/categories/rename` — keeping is the label
 * pointed at itself — and a split asks `/api/descriptions` what is under the
 * label, then writes one rule per answer, exactly as the command line does. So
 * the two can never disagree about what an answer meant.
 */

const review = {
  /* Labels still to ask about, as `/api/categories` reported them. */
  queue: [],
  /* Which of them is on screen. */
  at: 0,
  /* The descriptions under the label being split, when one is being split. */
  descriptions: [],
  /* Which of those is on screen. */
  into: 0,
  /* Whether the questions are still going, so closing reports once. */
  running: false,
  /* What the walk decided, for the line it leaves behind. */
  tally: { kept: 0, moved: 0, rules: 0, skipped: 0 },
};

/* Whether the question on screen is about a description rather than a label. */
const splitting = () => review.descriptions.length > 0;

function startReview() {
  guard(async () => {
    const report = await api("/api/categories");
    if (!report.unreviewed.length) {
      say(t("said.allReviewed", "every bank label is already decided"));
      return;
    }
    review.queue = report.unreviewed;
    review.at = 0;
    review.descriptions = [];
    review.into = 0;
    review.running = true;
    review.tally = { kept: 0, moved: 0, rules: 0, skipped: 0 };
    $("review-dialog").showModal();
    askLabel();
  });
}

/* Ask what one bank label means, or finish when none are left. */
function askLabel() {
  review.descriptions = [];
  review.into = 0;
  const group = review.queue[review.at];
  if (!group) {
    $("review-dialog").close();
    return;
  }

  $("review-progress").textContent = t(
    "review.progress",
    `label ${review.at + 1} of ${review.queue.length}`,
    { n: review.at + 1, n2: review.queue.length },
  );
  $("review-subject").textContent = group.label;
  const facts = [t("review.facts", `${group.transactions} transaction(s)`, { n: group.transactions })];
  const others = group.spellings.slice(1);
  if (others.length) {
    facts.push(t("review.alsoSpelled", `also spelled ${others.join(", ")}`, { name: others.join(", ") }));
  }
  $("review-facts").textContent = facts.join(" · ");

  $("review-prompt").textContent = t("review.category", "Your category");
  $("review-hint").textContent = t(
    "review.hint",
    "one of yours, or a new name — whatever you would call it",
  );
  $("review-save").textContent = t("review.save", "Save");
  const keep = $("review-keep");
  keep.hidden = false;
  keep.textContent = t("review.keep", `Keep "${group.label}"`, { name: group.label });
  $("review-split").textContent = t("review.split", "It means several things");
  $("review-skip").textContent = t("review.skip", "Skip");
  ask("");
}

/* Ask what one description under the label being split means. */
function askDescription() {
  const label = review.queue[review.at];
  const entry = review.descriptions[review.into];
  if (!entry) {
    // The rows nobody decided about keep the label, so it is offered again
    // next time: the same thing the command line leaves behind.
    review.at += 1;
    askLabel();
    return;
  }

  $("review-progress").textContent = t(
    "review.splitting",
    `"${label.label}": description ${review.into + 1} of ${review.descriptions.length}`,
    { name: label.label, n: review.into + 1, n2: review.descriptions.length },
  );
  $("review-subject").textContent = entry.description;
  $("review-facts").textContent = [
    t("review.facts", `${entry.transactions} transaction(s)`, { n: entry.transactions }),
    ...entry.totals.map((money) => `${money.text} ${money.currency}`),
  ].join(" · ");

  $("review-prompt").textContent = t("review.ruleCategory", "Category for this description");
  $("review-hint").textContent = t(
    "review.ruleHint",
    "this becomes a rule: every row with this description goes there",
  );
  $("review-save").textContent = t("review.saveRule", "Save the rule");
  $("review-keep").hidden = true;
  $("review-split").textContent = t("review.leaveRest", "Leave the rest");
  $("review-skip").textContent = t("review.skip", "Skip");
  ask("");
}

/* Put the box in front of the reader with `value` in it. */
function ask(value) {
  const box = $("review-category");
  box.value = value;
  box.focus();
  box.select();
  $("review-tally").textContent = t(
    "review.tally",
    `kept ${review.tally.kept}, moved ${review.tally.moved},` +
      ` ${review.tally.rules} rule(s), skipped ${review.tally.skipped}`,
    {
      n: review.tally.kept,
      n2: review.tally.moved,
      n3: review.tally.rules,
      n4: review.tally.skipped,
    },
  );
}

/* Point the label on screen at `category`, which may be a name of its own. */
function decide(category) {
  const group = review.queue[review.at];
  guard(async () => {
    const answer = await send("/api/categories/rename", { from: group.label, to: category });
    if (answer.to.toLowerCase() === group.label.toLowerCase()) {
      review.tally.kept += 1;
    } else {
      review.tally.moved += 1;
    }
    review.at += 1;
    askLabel();
    await refreshMeta();
  });
}

/* Write the rule the description on screen asks for. */
function ruleFor(category) {
  const entry = review.descriptions[review.into];
  guard(async () => {
    await send("/api/rules", { description: entry.description, category });
    review.tally.rules += 1;
    review.into += 1;
    askDescription();
    await refreshMeta();
  });
}

function initReview() {
  $("start-review").addEventListener("click", startReview);

  $("review-form").addEventListener("submit", (event) => {
    event.preventDefault();
    const category = $("review-category").value.trim();
    if (!category) {
      say(t("said.typeACategory", "type a category first"), true);
      $("review-category").focus();
      return;
    }
    if (splitting()) {
      ruleFor(category);
    } else {
      decide(category);
    }
  });

  // Keeping a label is pointing it at itself: it becomes a category of the
  // reader's own, and its other spellings are rewritten onto this one.
  $("review-keep").addEventListener("click", () => decide(review.queue[review.at].label));

  $("review-split").addEventListener("click", () => {
    if (splitting()) {
      // Done with this label; whatever is left keeps it.
      review.at += 1;
      askLabel();
      return;
    }
    const group = review.queue[review.at];
    guard(async () => {
      const usage = await api(`/api/descriptions?label=${encodeURIComponent(group.label)}`);
      review.descriptions = usage;
      review.into = 0;
      if (!usage.length) {
        say(t("said.allReviewed", "every bank label is already decided"));
        review.at += 1;
        askLabel();
        return;
      }
      askDescription();
    });
  });

  $("review-skip").addEventListener("click", () => {
    if (splitting()) {
      review.into += 1;
      askDescription();
      return;
    }
    review.tally.skipped += 1;
    review.at += 1;
    askLabel();
  });

  $("review-close").addEventListener("click", () => $("review-dialog").close());

  // Escape closes the dialog too, so the report hangs off the close itself.
  $("review-dialog").addEventListener("close", () => {
    if (!review.running) {
      return;
    }
    review.running = false;
    const { kept, moved, rules, skipped } = review.tally;
    say(
      kept + moved + rules === 0
        ? t("said.nothingReviewed", "nothing was decided")
        : t(
            "said.reviewed",
            `kept ${kept}, moved ${moved}, ${rules} rule(s) written, skipped ${skipped}`,
            { n: kept, n2: moved, n3: rules, n4: skipped },
          ),
    );
    guard(async () => {
      await Promise.all([refreshMeta(), LOADERS[state.view]()]);
    });
  });
}

/* ---------- sentences the page writes for itself ---------- */

/*
 * The server answers with the parts as well as its own English sentence, so
 * these are written here rather than shown as they arrived.
 */

function renamingSaid(answer) {
  const values = {
    from: answer.from,
    to: answer.to,
    n: answer.updated,
    labels: answer.labels,
    rules: answer.rules,
  };
  if (answer.kind === "label") {
    return t("said.label", `${answer.message} — ${answer.updated} row(s) updated`, values);
  }
  const key = answer.merged ? "said.merged" : "said.renamed";
  return t(key, `${answer.message} — ${answer.updated} row(s) updated`, values);
}

function removalSaid(answer) {
  const values = {
    name: answer.name,
    from: answer.name,
    to: answer.target,
    n: answer.labels,
    n2: answer.transactions,
  };
  const key =
    answer.kind === "category"
      ? "said.removedCategory"
      : answer.kind === "alias"
        ? "said.removedAlias"
        : "said.unknown";
  return t(key, answer.message, values);
}

/* ---------- views ---------- */

/* ---------- the two halves of the categories view ---------- */

/*
 * Categories and rules are one subject — a rule is a sentence about a category
 * — but two long tables one after the other read as a wall. They share a view
 * and take turns in it.
 */
function showPanel(panel) {
  state.panel = panel;
  for (const tab of document.querySelectorAll("[data-panel]")) {
    tab.setAttribute("aria-pressed", String(tab.dataset.panel === panel));
  }
  for (const name of ["vocabulary", "rules", "groups"]) {
    $(`panel-${name}`).hidden = name !== panel;
  }
}

const LOADERS = {
  transactions: loadTransactions,
  report: loadReport,
  budget: loadBudget,
  // The one view with nothing to fetch: it is the page explaining itself.
  about: async () => {},
  // Rules decide what a category means, so they are part of that view rather
  // than a section of their own.
  categories: async () => {
    await Promise.all([loadCategories(), loadRules(), loadGroups()]);
  },
};

async function guard(work) {
  try {
    await work();
  } catch (error) {
    say(error.message, true);
  }
}

async function show(view) {
  state.view = view;
  // The view lives in the fragment, so reloading, bookmarking and the back
  // button all land where the reader was.
  if (location.hash.slice(1) !== view) {
    history.replaceState(null, "", `#${view}`);
  }
  for (const tab of document.querySelectorAll(".tab")) {
    const current = tab.dataset.view === view;
    tab.classList.toggle("is-current", current);
    if (current) {
      tab.setAttribute("aria-current", "page");
    } else {
      tab.removeAttribute("aria-current");
    }
  }
  for (const section of document.querySelectorAll(".view")) {
    section.hidden = section.id !== `view-${view}`;
  }
  // Rules and categories are not filtered by period or currency; showing the
  // panel there would promise something the page does not do.
  $("filters").hidden = view !== "transactions" && view !== "report";
  await guard(LOADERS[view]);
}

/* Fill a datalist with what the database actually holds. */
function offerOptions(id, values) {
  $(id).replaceChildren(...values.map((value) => new Option(value, value)));
}

async function refreshMeta() {
  const meta = await api("/api/meta");
  // What the filter fields offer, and what the plain boxes suggest: the same
  // lists, read from what is actually stored.
  picked.category.offer(meta.categories);
  picked["exclude-category"].offer(meta.categories);
  picked.currency.offer(meta.currencies);
  picked.source.offer(meta.sources);
  offerOptions("known-categories", meta.categories);
  offerOptions("known-sources", meta.sources);
  offerOptions("known-currencies", meta.currencies);
  // The budget page's exclusions and the group form pick from the same list.
  // Offered here rather than when either page loads: this runs once and is
  // not awaited, so a page opened straight onto #budget or #categories draws
  // itself first — and a picker handed the empty list then would stay empty,
  // because nothing offers it again until something is written.
  budgetExcluded.offer(meta.categories);
  allCategories = meta.categories;
  offerUngrouped();
  // The filter panel's groups, and the datalist the two group boxes suggest
  // from. Both pages that filter are reached without loading the Categories
  // view, so this list cannot wait for `loadGroups`.
  picked.group.offer(meta.groups);
  offerOptions("known-groups", meta.groups);
  // Both the options and the chosen ones: the setting lives in the database,
  // so the dialog reads it from here rather than remembering it.
  incomeGroups.offer(meta.groups);
  incomeGroups.set(meta.income_groups);
  // The settings live in the database, so the dialog and the question asked
  // before reading rates both read them from here rather than remembering.
  state.mainCurrency = meta.main_currency;
  state.rateSite = meta.rate_site;
  $("settings-currency").value = meta.main_currency || "";
  // Rates are worth having between the currencies there are transactions in,
  // and the one reports are totalled in — the other two hundred the site
  // publishes are not this database's business. All of them to begin with,
  // since that is what somebody pressing the button almost always wants.
  const relevant = meta.currencies.slice();
  if (meta.main_currency && !relevant.includes(meta.main_currency)) {
    relevant.push(meta.main_currency);
  }
  ratesCurrencies.offer(relevant);
  ratesCurrencies.set(relevant);
}

function initForms() {
  $("filters").addEventListener("submit", (event) => {
    event.preventDefault();
    applyFilters();
  });

  $("clear-filters").addEventListener("click", () => {
    $("filters").reset();
    setPeriod(PERIOD_FIELDS.filters, "", "");
    for (const field of Object.values(picked)) {
      field.clear();
    }
    excludedDescriptions.clear();
    forgetFilters();
    guard(LOADERS[state.view]);
  });

  for (const tab of document.querySelectorAll(".tab")) {
    tab.addEventListener("click", () => {
      history.pushState(null, "", `#${tab.dataset.view}`);
      show(tab.dataset.view);
    });
  }

  window.addEventListener("popstate", () => show(opened()));

  for (const chip of document.querySelectorAll("[data-group]")) {
    chip.addEventListener("click", () => {
      state.groupBy = chip.dataset.group;
      for (const other of document.querySelectorAll("[data-group]")) {
        other.setAttribute("aria-pressed", String(other === chip));
      }
      guard(loadReport);
    });
  }

  for (const tab of document.querySelectorAll("[data-panel]")) {
    tab.addEventListener("click", () => showPanel(tab.dataset.panel));
  }

  $("rule-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const change = await send("/api/rules", {
        description: $("rule-description").value,
        category: $("rule-category").value,
        condition: $("rule-condition").checked,
      });
      say(
        t(
          "said.rule",
          `"${change.rule.description}" → ${change.rule.category}` +
            ` (${change.updated} stored transaction(s) updated)`,
          {
            name: change.rule.description,
            category: change.rule.category,
            n: change.updated,
          },
        ),
      );
      $("rule-description").value = "";
      $("rule-category").value = "";
      await Promise.all([loadRules(), refreshMeta()]);
    });
  });

  $("rule-test").addEventListener("click", () => guard(previewRule));
  $("preview-close").addEventListener("click", () => {
    $("rule-preview").hidden = true;
  });
  // A rule just saved is no longer a question, and the answer above it is
  // about a history that has since changed.
  $("rule-form").addEventListener("submit", () => {
    $("rule-preview").hidden = true;
  });

  $("rename-form").addEventListener("submit", (event) => {
    event.preventDefault();
    guard(async () => {
      const answer = await send("/api/categories/rename", {
        from: $("rename-from").value,
        to: $("rename-to").value,
      });
      say(renamingSaid(answer));
      $("rename-from").value = "";
      $("rename-to").value = "";
      await Promise.all([loadCategories(), refreshMeta()]);
    });
  });
}

// The view the address bar asks for, or the ledger itself.
function opened() {
  const view = location.hash.slice(1);
  if (view === "rules") {
    // Where the rules used to live, before they joined the categories.
    showPanel("rules");
    return "categories";
  }
  return Object.hasOwn(LOADERS, view) ? view : "transactions";
}

translate();
initTheme();
initFilters();
loadFilters();
initForms();
initEntry();
initEditor();
initReview();
initImportExport();
initRates();
initGroups();
initBudget();
// Nothing is drawn until the metadata is in. Several views read it — the
// budget needs the main currency, the group form the list of categories — and
// a view drawn before it arrives is not merely empty but *wrong*: the budget
// page announcing that no currency is chosen when one is, which is what it
// did on every reload that landed straight on `#budget`. One local request is
// a cheaper thing to wait for than that. `guard` swallows its own failure, so
// a server that cannot answer still gets a page rather than a blank one.
guard(refreshMeta).then(() => show(opened()));
