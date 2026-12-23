// Hebrew for Settings and the setup panels (Settings.tsx, SetupPanels.tsx, store.ts).
// Keys are the English text exactly. Also covers strings that reach those screens from Rust.
export const SETTINGS: Record<string, string> = {
  "Memory": "זיכרון",
  "Names and preferences George remembers across chats.": "שמות, כינויים והעדפות שג׳ורג׳ זוכר גם בשיחה חדשה.",
  "Learn and use memory": "למידה ושימוש בזיכרון",
  "George reviews every four requests or after a pause. Three consistent matches make an item active. Your edits take priority.": "ג׳ורג׳ מעדכן את הזיכרון אחרי כל ארבע בקשות או בהפוגה בשיחה. פריט נכנס לשימוש אחרי שלוש חזרות תואמות. עריכה שלך תמיד קודמת ללמידה אוטומטית.",
  "Learning and recall are paused. You can still manage saved items.": "הלמידה והשימוש בזיכרון מושהים. אפשר להמשיך לערוך את הפריטים.",
  "Add memory": "הוספת פריט",
  "Search memory": "חיפוש בזיכרון",
  "When I say (optional)": "כשאני אומר (לא חובה)",
  "For example, my browser": "למשל, הדפדפן שלי",
  "I mean": "אני מתכוון ל…",
  "General preference": "העדפה כללית",
  "For example, answer briefly in Hebrew": "למשל, תענה לי בקצרה בעברית",
  "Saved": "בזיכרון",
  "Saved by you": "נשמר על ידך",
  "Learned from {n} requests": "נלמד מתוך {n} בקשות",
  "{n} of 3 matches": "{n} מתוך 3 חזרות",
  "Still learning": "בתהליך למידה",
  "These items are not used yet. Review and save one to use it now.": "ג׳ורג׳ עדיין לא משתמש בפריטים האלה. אפשר לבדוק פריט ולשמור אותו לשימוש מיידי.",
  "Edit": "עריכה",
  "Review": "בדיקה ועריכה",
  "Remove memory": "מחיקת הפריט",
  "Yes, remove": "כן, למחוק",
  "Yes, clear everything": "כן, למחוק את כל הזיכרון",
  "Clear all memory": "מחיקת כל הזיכרון",
  "Saving…": "שומר…",
  "Saved locally": "נשמר במחשב",
  "No matching memories": "לא נמצאו פריטים מתאימים",
  "Nothing saved yet. Try saying “Remember that I prefer short answers.”": "עדיין אין פריטים. אפשר להגיד לג׳ורג׳ ״תזכור שאני מעדיף תשובות קצרות״.",
  "Memory is stored on this computer. Relevant items are shared with the model during desktop requests. Deleting memory leaves previous chats unchanged.": "הזיכרון נשמר במחשב הזה. בבקשות מהמחשב ג׳ורג׳ משתף עם המודל פריטים רלוונטיים. מחיקה מהזיכרון לא משנה שיחות קודמות.",
  "Could not save memory. Try again.": "שמירת הזיכרון נכשלה. כדאי לנסות שוב.",
  "Could not read memory. The file was left untouched.": "לא הצלחתי לקרוא את הזיכרון. הקובץ נשאר ללא שינוי.",
  "Retry": "ניסיון נוסף",
  "Saved to memory": "שמרתי בזיכרון",
  "Turn on memory in Settings first.": "צריך להפעיל את הזיכרון בהגדרות.",
  "Memory is full. Remove an item to make room.": "הזיכרון מלא. צריך למחוק פריט כדי לפנות מקום.",
  "Use a short description without passwords, codes or personal numbers.": "יש לכתוב תיאור קצר בלי סיסמאות, קודים או מספרי זיהוי.",
  "This item already exists. Edit it in the list.": "הפריט כבר קיים. אפשר לערוך אותו ברשימה.",

  // Pages
  "Assistant": "עוזר",
  "The agent that does George's thinking, on your own account.": "הסוכן שחושב בשביל ג׳ורג׳, בחשבון שלך.",
  "Listening": "האזנה",
  "How you talk to George, and where your voice becomes text.": "איך מדברים עם ג׳ורג׳, ואיפה הקול שלך הופך לטקסט.",
  "Voice": "קול",
  "How George sounds when he answers.": "איך ג׳ורג׳ נשמע כשהוא עונה.",
  "{computer} control": "שליטה ב-{computer}",
  "Working in the apps on your {computer}, and what George is allowed.": "עבודה באפליקציות ב-{computer} שלך, ומה ג׳ורג׳ רשאי לעשות.",
  "Phone": "טלפון",
  "George on your Android phone.": "ג׳ורג׳ בטלפון האנדרואיד שלך.",
  "Shortcuts": "קיצורים",
  "The talk key, and a game controller if you have one.": "מקש הדיבור, ושלט משחק אם יש לך.",
  "General": "כללי",
  "Language, updates, sounds and the rest.": "שפה, עדכונים, צלילים וכל השאר.",
  "Settings": "הגדרות",
  "Settings pages": "עמודי ההגדרות",
  "Close": "סגירה",

  // Language
  "Language": "שפה",
  "App language": "שפת האפליקציה",
  "Same as the system": "כמו במערכת",

  // Shortcuts
  "Press the keys…": "יש להקיש על המקשים…",
  "None": "ללא",
  "Clear": "ניקוי",
  "Keyboard": "מקלדת",
  "Hold to talk": "החזקה לדיבור",
  "From any app: hold, speak, let go and it's sent. A quick tap just brings George up.":
    "מכל אפליקציה: מחזיקים, מדברים, משחררים – וזה נשלח. הקשה קצרה רק פותחת את ג׳ורג׳.",
  "Game controller": "שלט משחק",
  "Use a controller with George": "שימוש בשלט עם ג׳ורג׳",
  "Works whichever app is in front, over USB or Bluetooth.": "עובד בכל אפליקציה שבחזית, דרך USB או Bluetooth.",
  "Same button twice": "אותו כפתור פעמיים",
  "In other apps": "באפליקציות אחרות",
  "Use the controller as a mouse": "שימוש בשלט כעכבר",
  "Right stick moves the pointer, ✕ and ○ click, left stick scrolls.": "הסטיק הימני מזיז את הסמן, ✕ ו-○ לוחצים, הסטיק השמאלי גולל.",
  "George may move the pointer and type": "ג׳ורג׳ רשאי להזיז את הסמן ולהקליד",
  "Needed to move the pointer and type": "נדרש כדי להזיז את הסמן ולהקליד",
  "Reset buttons to defaults": "איפוס הכפתורים לברירת המחדל",

  // Controller buttons
  "✕ Cross": "✕ איקס",
  "○ Circle": "○ עיגול",
  "□ Square": "□ ריבוע",
  "△ Triangle": "△ משולש",
  "L3 (left stick press)": "L3 (לחיצה על הסטיק השמאלי)",
  "R3 (right stick press)": "R3 (לחיצה על הסטיק הימני)",
  "D-pad up": "חץ למעלה",
  "D-pad down": "חץ למטה",
  "D-pad left": "חץ שמאלה",
  "D-pad right": "חץ ימינה",

  // Controller actions
  "Anywhere, with R2 held": "בכל מקום, עם R2 לחוץ",
  "These work whichever app is in front.": "אלה עובדים בכל אפליקציה שבחזית.",
  "Talk to George (hold)": "דיבור עם ג׳ורג׳ (החזקה)",
  "Stop the answer and the voice": "עצירת התשובה והקול",
  "Dictation": "הכתבה",
  "Hold to speak. In George it's sent; in another app it's typed into the field you're in.":
    "מחזיקים ומדברים. בג׳ורג׳ זה נשלח; באפליקציה אחרת זה מוקלד בשדה שבו נמצאים.",
  "Dictate (hold)": "הכתבה (החזקה)",
  "In George's window": "בחלון של ג׳ורג׳",
  "The left stick scrolls the conversation.": "הסטיק השמאלי גולל את השיחה.",
  "Send what's written": "שליחת מה שנכתב",
  "Cancel or quiet": "ביטול או השתקה",
  "Previous chat": "השיחה הקודמת",
  "Next chat": "השיחה הבאה",
  "New chat": "שיחה חדשה",

  // Updates
  "Updates": "עדכונים",
  "Get new versions": "קבלת גרסאות חדשות",
  "George looks on GitHub a few times a day, fetches a new version quietly, and waits for you to restart. Nothing about you is sent.":
    "ג׳ורג׳ בודק ב-GitHub כמה פעמים ביום, מוריד גרסה חדשה בשקט ומחכה שתפעיל מחדש. שום מידע עליך לא נשלח.",
  "George {version}": "ג׳ורג׳ {version}",
  "George {version} is ready. Press Restart to update, in the sidebar.": "ג׳ורג׳ {version} מוכן. כדי לעדכן, יש ללחוץ על ״הפעלה מחדש״ בסרגל הצד.",
  "George {version} is out, but {why}.": "ג׳ורג׳ {version} יצא, אבל {why}.",
  "This is the newest version.": "זו הגרסה החדשה ביותר.",
  "Looking…": "מחפש…",
  "Look now": "בדיקה עכשיו",
  // Reasons from Rust (release.rs), shown inside the sentence above.
  "a build of your own is waiting": "גרסה שבנית בעצמך ממתינה",
  "there's none for this kind of computer": "אין גרסה לסוג המחשב הזה",
  "this George was signed by someone else. Download the new one from its releases page":
    "הג׳ורג׳ הזה נחתם על ידי מישהו אחר. אפשר להוריד את החדש מעמוד הגרסאות שלו",

  // General
  "Start while I'm still talking": "להתחיל בזמן שאני עוד מדבר",
  "At each pause, George hands the agent what you've said so far, so it's already working by the time you finish. It holds anything that can't be undone until you're done. Needs transcription on this {computer}.":
    "בכל הפסקה ג׳ורג׳ מעביר לסוכן את מה שאמרת עד עכשיו, כך שהוא כבר עובד עד שמסיימים. כל מה שאי אפשר לבטל ממתין עד שסיימת. דורש תמלול ב-{computer} הזה.",
  "Sound when I stop talking": "צליל כשאני מפסיק לדבר",
  "A short chime the moment you let go of the key, so you know you were heard.": "צליל קצר ברגע שמשחררים את המקש, כדי לדעת ששמעו אותך.",
  "On screen": "על המסך",
  "Companion by the pointer": "מלווה ליד הסמן",
  "A small George mark that follows your pointer in every app, and shows when George is listening, working or answering.":
    "סמל קטן של ג׳ורג׳ שעוקב אחרי הסמן בכל אפליקציה, ומראה מתי ג׳ורג׳ מקשיב, עובד או עונה.",
  "Setup": "הגדרה ראשונית",
  "Run the setup again": "הפעלת ההגדרה הראשונית מחדש",
  "Goes back through the first-run steps. Your chats stay.": "חוזר על שלבי ההפעלה הראשונה. השיחות שלך נשמרות.",
  "Start": "התחלה",

  // Assistant
  "Copy": "העתקה",
  "Installing…": "מתקין…",
  "{company}: your API key ending in {ending}.": "{company}: מפתח ה-API שלך שמסתיים ב-{ending}.",
  "Using your {company} API key ending in {ending}, instead of its sign-in.":
    "בשימוש מפתח ה-API שלך מ-{company} שמסתיים ב-{ending}, במקום ההתחברות.",
  "Check": "בדיקה",
  "Remove": "הסרה",
  "Or use an API key from {company}. What George does is then billed to that key.":
    "או להשתמש במפתח API מ-{company}. מה שג׳ורג׳ עושה יחויב אז על המפתח הזה.",
  "Grok uses the key only while it isn't signed in: its own sign-in comes first.":
    "Grok משתמש במפתח רק כשהוא לא מחובר: ההתחברות שלו קודמת.",
  "{company} API key": "מפתח API של {company}",
  "Save": "שמירה",
  "Not found on this {computer}": "לא נמצא ב-{computer} הזה",
  "Missing": "חסר",
  "Not signed in": "לא מחובר",
  "Detected": "נמצא",
  "Run this in {terminal} and sign in, then check again:": "יש להריץ את זה ב-{terminal} ולהתחבר, ואז לבדוק שוב:",
  "Install it from {terminal}, sign in, then check again:": "יש להתקין מ-{terminal}, להתחבר, ואז לבדוק שוב:",
  "OpenCode can use an API key from any of these. A key saved here is the same one that company's own agent uses.":
    "OpenCode יכול להשתמש במפתח API מכל אחת מאלה. מפתח שנשמר כאן הוא אותו מפתח שבו משתמש הסוכן של אותה חברה.",
  "Check again": "בדיקה חוזרת",
  "George needs at least one of these to answer.": "ג׳ורג׳ צריך לפחות אחד מאלה כדי לענות.",
  "You can switch between them at any time from the top of the chat, even in the middle of a conversation.":
    "אפשר לעבור ביניהם בכל רגע מראש הצ׳אט, גם באמצע שיחה.",
  "Act without asking": "פעולה בלי לשאול",
  "Lets the agent run any command on this {computer} with no confirmation. Off, it can read files and edit yours, and commands are refused: a card in the chat offers to turn this on when that gets in the way. George asks before sending, paying or deleting in apps, but an agent that can run commands could get around it, so turn this on only if you trust it with your {computer}.":
    "מאפשר לסוכן להריץ כל פקודה ב-{computer} הזה בלי אישור. כשכבוי, הוא יכול לקרוא קבצים ולערוך את שלך, ופקודות נדחות: כרטיס בצ׳אט מציע להפעיל את זה כשזה מפריע. ג׳ורג׳ שואל לפני שליחה, תשלום או מחיקה באפליקציות, אבל סוכן שמריץ פקודות יכול לעקוף את זה, אז כדאי להפעיל רק אם הוא אמין עליך עם ה-{computer} שלך.",
  "{provider} (through OpenCode)": "{provider} (דרך OpenCode)",
  "the company whose model OpenCode uses": "החברה שהמודל שלה משמש את OpenCode",

  // Permissions
  "Microphone": "מיקרופון",
  "to hear you": "כדי לשמוע אותך",
  "Accessibility": "נגישות",
  "to click and type": "כדי ללחוץ ולהקליד",
  "Screen Recording": "הקלטת מסך",
  "to see the screen": "כדי לראות את המסך",
  "Allow": "מתן הרשאה",
  "Allowed": "מאושר",
  "Allow {name}": "מתן הרשאה ל{name}",
  "Switch the microphone on for desktop apps in the Settings page that opens.":
    "יש להפעיל את המיקרופון לאפליקציות שולחן עבודה בעמוד ההגדרות שנפתח.",
  "Agree when macOS asks, or switch George on in the System Settings page that opens. If it still says Allow here afterwards, quit George and open it again.":
    "יש לאשר כש-macOS שואל, או להפעיל את ג׳ורג׳ בעמוד הגדרות המערכת שנפתח. אם עדיין כתוב כאן ״מתן הרשאה״ אחר כך, יש לצאת מג׳ורג׳ ולפתוח אותו מחדש.",

  // Listening
  "Detect automatically": "זיהוי אוטומטי",
  "Recommended": "מומלץ",
  "Downloading, {pct}%": "מוריד, {pct}%",
  "Stop the download": "עצירת ההורדה",
  "Ready": "מוכן",
  "Another model is downloading": "מודל אחר בהורדה",
  "Hold a key": "החזקת מקש",
  "George listens only while the talk key is down.": "ג׳ורג׳ מקשיב רק כשמקש הדיבור לחוץ.",
  "Say “Hey George”": "לומר ״Hey George״",
  "Then just talk, also while he works or answers. After {time} of quiet, or “thanks, that's all”, he waits for his name again.":
    "ואז פשוט מדברים, גם כשהוא עובד או עונה. אחרי {time} של שקט, או ״תודה, זה הכול״, הוא מחכה שוב לשמו.",
  "How long he waits for your reply": "כמה זמן הוא ממתין לתשובה שלך",
  "{n} seconds": "{n} שניות",
  "1 minute": "דקה",
  "{n} minutes": "{n} דקות",
  "The microphone stays on, and {system} shows that it does. What's heard is written down on this {computer}, and anything not meant for George is forgotten at once. Once he's awake, whatever he hears is a request, from anyone in the room. Headphones keep him from hearing himself. The talk key still works.":
    "המיקרופון נשאר פתוח, ו-{system} מציג זאת. מה שנשמע מתומלל ב-{computer} הזה, וכל מה שלא מיועד לג׳ורג׳ נשכח מיד. ברגע שהוא ער, כל מה שהוא שומע הוא בקשה, מכל מי שבחדר. אוזניות מונעות ממנו לשמוע את עצמו. מקש הדיבור ממשיך לעבוד.",
  "On this {computer}": "ב-{computer} הזה",
  "Whisper runs locally. Private, free, and works offline.": "Whisper רץ מקומית. פרטי, חינמי ועובד בלי אינטרנט.",
  "Runs on this PC. Private, free, and works offline.": "רץ ב־PC הזה. פרטי, חינמי ועובד בלי אינטרנט.",
  "Whisper's models are slow on a PC: a sentence can take half a minute. Zipformer is the one that keeps up.":
    "המודלים של Whisper איטיים ב־PC: משפט אחד יכול לקחת חצי דקה. Zipformer הוא זה שעומד בקצב.",
  "Hebrew, by Yakov Kolani and ivrit.ai. Small, and answers at once on any PC.": "עברית, מאת Yakov Kolani ו־ivrit.ai. קטן, ועונה מיד בכל PC.",
  "Local transcription runs on whisper.cpp, which isn't installed yet.": "התמלול המקומי רץ על whisper.cpp, שעדיין לא מותקן.",
  "It installs with Homebrew, which is missing too: get it from brew.sh first.": "הוא מותקן עם Homebrew, שגם הוא חסר: יש להתקין אותו קודם מ-brew.sh.",
  "Install {tool}": "התקנת {tool}",
  "{tool} is installed": "{tool} מותקן",
  "Download the recommended model to talk to George. It turns your voice into text right here on this {computer}, so nothing you say is sent anywhere.":
    "כדי לדבר עם ג׳ורג׳ יש להוריד את המודל המומלץ. הוא הופך את הקול שלך לטקסט כאן ב-{computer} הזה, כך ששום דבר שנאמר לא נשלח לשום מקום.",
  "In the cloud": "בענן",
  "Google Gemini transcribes your recordings. Nothing to download; needs an API key.": "Google Gemini מתמלל את ההקלטות. אין מה להוריד; נדרש מפתח API.",
  "No voice input": "בלי קלט קולי",
  "Type only. You can turn this on later.": "הקלדה בלבד. אפשר להפעיל את זה אחר כך.",
  "Language you speak": "השפה שבה מדברים",
  // Whisper model notes, from Rust (whisper.rs).
  "Best all-round. Fast and accurate in most languages.": "הטוב ביותר לכל מטרה. מהיר ומדויק ברוב השפות.",
  "Tuned for Hebrew by ivrit.ai. The most accurate for Hebrew speech.": "מכוונן לעברית על ידי ivrit.ai. המדויק ביותר לדיבור בעברית.",
  "Lighter and quicker, a little less accurate.": "קל ומהיר יותר, קצת פחות מדויק.",
  "Tiny download for older Macs. Fine for clear English.": "הורדה קטנה למחשבי Mac ישנים. מתאים לאנגלית ברורה.",

  // Voice
  "{what}… You can close this, it goes on.": "{what}… אפשר לסגור, זה ממשיך.",
  "{what}, {pct}%": "{what}, {pct}%",
  "Downloading": "מוריד",
  "Downloading the voices": "מוריד את הקולות",
  "Setting up": "מגדיר",
  "Four voices that speak Hebrew, English, Spanish, Italian and German, offline on this computer.":
    "ארבעה קולות שמדברים עברית, אנגלית, ספרדית, איטלקית וגרמנית, בלי אינטרנט במחשב הזה.",
  // BlueTTS limits, from Rust (blue.rs).
  "Its voices need a Mac with Apple silicon. The Mac's own voices work on this one.":
    "הקולות שלו דורשים Mac עם Apple silicon. הקולות של ה-Mac עצמו עובדים במחשב הזה.",
  "It needs macOS 14 or later.": "נדרש macOS 14 ואילך.",
  "No voice": "בלי קול",
  "Answers stay in writing.": "התשובות נשארות בכתב.",
  "BlueTTS · natural voices": "BlueTTS · קולות טבעיים",
  "Hebrew, English and more": "עברית, אנגלית ועוד",
  "Listen": "האזנה",
  "Voices of your {computer}": "הקולות של ה-{computer} שלך",
  // Shown only when there are at least two voices.
  "Show all {n} voices": "הצגת כל {n} הקולות",
  "These are the voices Windows has. More languages can be added in its Settings, under Time & language, Speech.":
    "אלה הקולות שיש ב-Windows. אפשר להוסיף שפות בהגדרות שלו, תחת זמן ושפה ← דיבור.",
  "These are your Mac's voices. Better-sounding ones can be added in System Settings → Accessibility → Spoken Content → System Voice → Manage Voices.":
    "אלה הקולות של ה-Mac שלך. אפשר להוסיף קולות טובים יותר בהגדרות המערכת ← נגישות ← תוכן מוקרא ← קול המערכת ← ניהול קולות.",
  "Read answers aloud": "הקראת תשובות",
  "Off, an answer is read only when you press the speaker under it.": "כשכבוי, תשובה מוקראת רק בלחיצה על הרמקול שמתחתיה.",

  // Mac control
  "Let George work on the screen": "לאפשר לג׳ורג׳ לעבוד על המסך",
  "It looks at your whole screen, and clicks and types for you when you ask, with the same model as the rest of the chat. While it works, pictures of the screen go to {company} (you're using {agent}), so close what you don't want seen. Move the mouse and it waits; press Escape twice and it stops.":
    "הוא רואה את כל המסך, ולוחץ ומקליד בשבילך כשמבקשים, עם אותו מודל כמו בשאר הצ׳אט. בזמן העבודה, תמונות של המסך נשלחות אל {company} (בשימוש: {agent}), אז כדאי לסגור את מה שלא רוצים שייראה. הזזת העכבר עוצרת אותו לרגע; שתי לחיצות על Escape עוצרות אותו.",
  "Look at the screen as soon as I start talking": "להסתכל על המסך ברגע שאני מתחיל לדבר",
  "George starts sooner this way. A picture of the screen goes to {company} when someone begins to speak while he's listening, before it's known what they'll ask. Off, the first picture is taken only once you've asked for something.":
    "ככה ג׳ורג׳ מתחיל מהר יותר. תמונה של המסך נשלחת ל-{company} כשמישהו מתחיל לדבר בזמן שהוא מקשיב, עוד לפני שיודעים מה הבקשה. כשזה כבוי, התמונה הראשונה מצולמת רק אחרי שביקשת משהו.",
  "Optional. Finds open browser tabs and named buttons without a picture, and lets the agent finish a job inside an app.":
    "אופציונלי. מוצא כרטיסיות פתוחות בדפדפן וכפתורים לפי שם בלי צילום מסך, ומאפשר לסוכן לסיים משימה בתוך אפליקציה.",
  "It installs with npm, which isn't on this {computer}. Install Node.js from nodejs.org, then check again.":
    "הוא מותקן עם npm, שלא קיים ב-{computer} הזה. יש להתקין Node.js מ-nodejs.org, ואז לבדוק שוב.",
};
