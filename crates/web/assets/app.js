/* ---------- bms — the page ---------- */

const THEMES = ["system", "light", "dark"];
const MARKS = { system: "◐", light: "☀", dark: "☾" };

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
  "said.byRules": "строка снова «{category}» — так решили правила",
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

const state = {
  view: "transactions",
  groupBy: "category",
  panel: "vocabulary",
  mainCurrency: null,
  rateSite: "",
};

const $ = (id) => document.getElementById(id);

const REPORT_COLUMNS = 6;

const PREVIEW_CATEGORY = "?";

const BUCKETS = {
  "(uncategorised)": ["unreviewed", "uncategorised"],
  "(no group)": ["report.noGroup", "no group"],
};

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
  root.style.colorScheme = theme === "system" ? "" : theme;
  try {
    window.ipc?.postMessage(`theme:${theme}`);
  } catch {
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
  }
  applyTheme(THEMES.includes(stored) ? stored : "system");
  $("theme").addEventListener("click", () => {
    const current = document.documentElement.getAttribute("data-theme") || "system";
    const next = THEMES[(THEMES.indexOf(current) + 1) % THEMES.length];
    applyTheme(next);
    try {
      localStorage.setItem("bms-theme", next);
    } catch {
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

const FILTERS_KEY = "bms-filters";

const picked = {};

let excludedDescriptions = null;

let ratesCurrencies = null;

let budgetExcluded = null;
let groupCategories = null;
let incomeGroups = null;

function filterQuery() {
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
  }
}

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
  }
}

/* ---------- chips ---------- */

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
      event.preventDefault();
      if (field.take()) {
        applyFilters();
      }
    }
  });
  box.addEventListener("change", () => {
    if (field.take()) {
      applyFilters();
    }
  });
  return field;
}

/* ---------- a field that picks from a list ---------- */

function pickerField(
  name,
  emptyKey = "any",
  emptyEnglish = "any",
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
    box.placeholder = field.values.length ? "" : t(emptyKey, emptyEnglish);
  };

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
  document.addEventListener("pointerdown", (event) => {
    if (!list.hidden && !list.contains(event.target) && event.target !== box) {
      close();
    }
  });

  field.render();
  return field;
}

/* ---------- the budget ---------- */

const budget = {
  month: null,
  span: 12,
};

function thisMonth() {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
}

function monthName(month) {
  const [year, number] = month.split("-");
  const when = new Date(Number(year), Number(number) - 1, 1);
  return new Intl.DateTimeFormat(LANGUAGE, { month: "long", year: "numeric" }).format(when);
}

function stepMonth(count) {
  const [year, number] = budget.month.split("-").map(Number);
  const when = new Date(year, number - 1 + count, 1);
  budget.month = `${when.getFullYear()}-${String(when.getMonth() + 1).padStart(2, "0")}`;
  guard(loadBudget);
}

function budgetBar(line) {
  const row = element("div", "budget-row");
  const name = element("div", "budget-name", line.group);
  const track = element("div", line.over ? "budget-track is-over" : "budget-track");
  const planned = line.planned_converted ? line.planned_converted.minor : 0;
  const full = Math.max(Math.abs(planned), Math.abs(line.spent.minor));
  const spent = element("div", line.spent.minor < 0 ? "budget-spent is-income" : "budget-spent");
  spent.style.width = full > 0 ? `${(Math.abs(line.spent.minor) / full) * 100}%` : "0";
  track.append(spent);
  if (line.planned_converted && full > 0) {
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
    totals.push(
      card("budget.received", "Came in", month.received.text, [
        [t("budget.receivedHint", "through the income groups"), ""],
      ]),
    );
  }
  if (month.ungrouped.minor !== 0) {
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

const CHART = { width: 760, height: 260, left: 84, right: 16, top: 16, bottom: 34 };

function svg(tag, attributes = {}) {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [name, value] of Object.entries(attributes)) {
    node.setAttribute(name, String(value));
  }
  return node;
}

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

function ticks(low, high) {
  const span = high - low || 1;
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
    0,
  ];
  const lowest = Math.min(...values);
  const highest = Math.max(...values);
  const marks = ticks(lowest, highest);
  const room = (Math.max(highest, ...marks) - Math.min(lowest, ...marks) || 1) * 0.1;
  const low = Math.min(lowest, ...marks) - room;
  const high = Math.max(highest, ...marks) + room;

  const plotWidth = CHART.width - CHART.left - CHART.right;
  const plotHeight = CHART.height - CHART.top - CHART.bottom;
  const x = (at) =>
    CHART.left + (points.length === 1 ? plotWidth / 2 : (at / (points.length - 1)) * plotWidth);
  const y = (minor) =>
    CHART.top + plotHeight - ((minor - low) / (high - low || 1)) * plotHeight;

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
    const [year, month] = point.month.split("-");
    label.textContent = `${month}/${year.slice(2)}`;
    chart.append(label);
  });

  chart.append(
    ...series(points, planned, x, y, "planned", (point) => point.planned_profit.minor),
    ...series(points, points, x, y, "actual", (point) => point.actual_profit.minor),
  );
}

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

function labelKey(label) {
  return label.toLowerCase().replace(/ё/g, "е").trim().replace(/\s+/g, " ");
}

let allCategories = [];
let groupedCategories = [];

function offerUngrouped() {
  const taken = new Set(groupedCategories.map(labelKey));
  const free = allCategories.filter((category) => !taken.has(labelKey(category)));
  groupCategories.offer(free);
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
  groupCategories = pickerField("group-categories", "groups.pick", "Кафе, Рестораны…", () => {});

  $("group-form").addEventListener("submit", (event) => {
    event.preventDefault();
    groupCategories.take();
    const categories = groupCategories.values.slice();
    const group = $("group-name").value.trim();
    if (!categories.length) {
      say(t("said.noCategories", "choose at least one category"), true);
      return;
    }
    guard(async () => {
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

const period = {
  month: null,
  pending: null,
  field: null,
};

const PERIOD_FIELDS = {
  filters: {
    from: "from",
    to: "to",
    box: "period",
    changed: () => applyFilters(),
    host: () => document.body,
  },
  rates: {
    from: "rates-from",
    to: "rates-to",
    box: "rates-period",
    changed: () => {},
    host: () => $("rates-dialog"),
  },
};

function isoDay(date) {
  const pad = (number) => String(number).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function fromIso(text) {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text || "");
  return parts ? new Date(Number(parts[1]), Number(parts[2]) - 1, Number(parts[3])) : null;
}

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

function weekdayNames() {
  const format = new Intl.DateTimeFormat(LANGUAGE, { weekday: "short" });
  return Array.from({ length: 7 }, (unused, day) =>
    format.format(new Date(2026, 0, 5 + day)),
  );
}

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

function chooseDay(date) {
  const field = period.field;
  if (!period.pending) {
    period.pending = date;
    setPeriod(field, isoDay(date), "");
    drawCalendar();
    return;
  }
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
      if (open) {
        hideFloating(pop);
      }
      if (open && period.field === field) {
        return;
      }
      period.field = field;
      pop.remove();
      field.host().append(pop);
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
  picked["exclude-category"] = pickerField("exclude-category", "none", "nothing");
  excludedDescriptions = chipField("exclude-description", "excluded-descriptions");
  initPeriod();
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

const POPOVER = typeof HTMLElement.prototype.showPopover === "function";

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
      const released = await send("/api/transactions/category", {
        fingerprint: row.fingerprint,
      });
      say(
        released.category
          ? t("said.byRules", `this row is ${released.category} again, by the rules`, {
              category: released.category,
            })
          : t("said.released", "the rules decide this row again"),
      );
      await loadTransactions();
    });
  });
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

function approximateCard(approximate, site) {
  const card = element("dl", "total total--approximate");
  const heading = element(
    "dt",
    null,
    t("report.totalIn", `Total in ${approximate.currency}`, { currency: approximate.currency }),
  );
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

  const widest = {};
  for (const row of report.rows) {
    widest[row.currency] = Math.max(widest[row.currency] || 0, row.expense.minor);
  }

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
  $("converted-on").textContent =
    report.approximate && !report.approximate.exact ? ` (${report.approximate.on})` : "";

  const widest = report.converted.reduce(
    (most, row) => Math.max(most, row.expense.minor),
    0,
  );
  const body = $("converted-body");
  body.replaceChildren(...report.converted.map((row) => convertedRow(row, widest)));
}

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

function currencyHead(currency) {
  const tr = element("tr", "group-head");
  const cell = element("th", null, currency);
  cell.colSpan = REPORT_COLUMNS;
  cell.scope = "colgroup";
  tr.append(cell);
  return tr;
}

function reportRow(row, widest) {
  const tr = element("tr");
  tr.append(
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
      category: $("rule-category").value.trim() || PREVIEW_CATEGORY,
      condition: $("rule-condition").checked,
    });
  } catch (error) {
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
    note.hidden = false;
    note.className = "note preview-hint";
    note.textContent = t(
      "preview.notTicked",
      "This reads as a condition, but it was tried as a plain description. " +
        'Tick "This is a condition" above and test again.',
    );
  } else if (preview.matched !== preview.moving) {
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

function previewRow(row, would) {
  const transaction = row.transaction;
  const tr = element("tr", row.would_move ? null : "is-kept");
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
  box.hidden = false;
}

function initImportExport() {
  $("download").addEventListener("click", () => {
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

const entry = {
  editing: null,
  adding: {},
};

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
    $("entry-amount").value = row.amount.text.replace("-", "");
    $("entry-currency").value = row.amount.currency;
    for (const choice of document.querySelectorAll('#entry-form input[name="entry-kind"]')) {
      choice.checked = choice.value === row.kind;
    }
  } else if (!$("entry-date").value) {
    $("entry-date").value = new Date().toISOString().slice(0, 10);
  }
  $("entry-dialog").showModal();
}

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

const named = (row) => ({
  name: row.description,
  amount: `${row.amount.text} ${row.amount.currency}`,
});

function initRates() {
  const dialog = $("rates-dialog");
  ratesCurrencies = pickerField("rates-currency", "rates.pick", "pick at least two", () => {});

  $("load-rates").addEventListener("click", () => {
    if (!state.mainCurrency) {
      say(t("said.noCurrency", "choose a main currency in Settings"));
      return;
    }
    $("rates-note").textContent = t(
      "rates.note",
      `One reading a week over the period, and its last day, from ${state.rateSite}.` +
        ` A currency code and a date are all that leave this computer.`,
      { site: state.rateSite },
    );
    const today = isoDay(new Date());
    const to = $("to").value || today;
    setPeriod(PERIOD_FIELDS.rates, $("from").value || to, to);
    $("rates-report").hidden = true;
    dialog.showModal();
  });

  $("rates-close").addEventListener("click", () => dialog.close());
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
        $("entry-description").value = "";
        $("entry-amount").value = "";
        $("entry-amount").focus();
      }
      await Promise.all([refreshMeta(), LOADERS[state.view]()]);
    });
  });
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
  about: async () => {},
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
  $("filters").hidden = view !== "transactions" && view !== "report";
  await guard(LOADERS[view]);
}

function offerOptions(id, values) {
  $(id).replaceChildren(...values.map((value) => new Option(value, value)));
}

async function refreshMeta() {
  const meta = await api("/api/meta");
  picked.category.offer(meta.categories);
  picked["exclude-category"].offer(meta.categories);
  picked.currency.offer(meta.currencies);
  picked.source.offer(meta.sources);
  offerOptions("known-categories", meta.categories);
  offerOptions("known-sources", meta.sources);
  offerOptions("known-currencies", meta.currencies);
  budgetExcluded.offer(meta.categories);
  allCategories = meta.categories;
  offerUngrouped();
  picked.group.offer(meta.groups);
  offerOptions("known-groups", meta.groups);
  incomeGroups.offer(meta.groups);
  incomeGroups.set(meta.income_groups);
  state.mainCurrency = meta.main_currency;
  state.rateSite = meta.rate_site;
  $("settings-currency").value = meta.main_currency || "";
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

/* ---------- sentences the page writes for itself ---------- */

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

function opened() {
  const view = location.hash.slice(1);
  if (view === "rules") {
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
initImportExport();
initRates();
initGroups();
initBudget();
guard(refreshMeta).then(() => show(opened()));
