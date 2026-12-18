// Hebrew for messages the native side returns and the window shows, keyed by their exact English.
export const RUST: Record<string, string> = {
  // Agents
  "The model took too long to answer.": "המודל לא ענה בזמן. עצרתי.",
  "The model stopped responding after a step. Check the screen before continuing.": "המודל הפסיק לענות אחרי פעולה. כדאי לבדוק מה קרה על המסך לפני שממשיכים.",
  "This version of OpenCode can't work on the screen.": "הגרסה הזו של OpenCode לא יכולה לעבוד על המסך.",
  "It stopped with an error.": "זה נעצר עם שגיאה.",
  "Claude Code isn't installed.": "Claude Code לא מותקן.",
  "Codex isn't installed.": "Codex לא מותקן.",
  "It stopped while starting up.": "זה נעצר בזמן ההפעלה.",
  "Codex didn't open a conversation.": "Codex לא פתח שיחה.",
  "The agent didn't start.": "הסוכן לא הופעל.",
  "The agent isn't running any more.": "הסוכן כבר לא פועל.",
  "Claude Code stopped with an error.": "Claude Code נעצר עם שגיאה.",
  "Codex refused the request.": "Codex סירב לבקשה.",
  "Codex stopped with an error.": "Codex נעצר עם שגיאה.",
  "Claude stopped with an error.": "Claude נעצר עם שגיאה.",

  // Live mode and the screen
  "The model isn't running any more.": "המודל כבר לא פועל.",
  "The model didn't answer.": "המודל לא ענה.",
  "The model stopped with an error.": "המודל נעצר עם שגיאה.",
  "This model can't see the screen well enough to work on it. Pick another model, or turn Screen off.":
    "המודל הזה לא רואה את המסך מספיק טוב כדי לעבוד עליו. אפשר לבחור מודל אחר, או לכבות את ״מסך״.",
  "Live didn't start.": "מצב Live לא הופעל.",
  "George can't see the screen. Allow Screen Recording for it in System Settings.": "ג׳ורג׳ לא רואה את המסך. צריך לאשר לו הקלטת מסך בהגדרות המערכת.",
  "George can't see the screen. Allow it under System Settings, Privacy & Security, Screen Recording, then quit George and open it again.":
    "ג׳ורג׳ לא רואה את המסך. צריך לאשר את זה בהגדרות המערכת, תחת ״פרטיות ואבטחה״, ״הקלטת מסך״, ואז לצאת מג׳ורג׳ ולפתוח אותו מחדש.",
  "George needs the Accessibility permission to use the mouse and keyboard.": "ג׳ורג׳ צריך הרשאת נגישות כדי להשתמש בעכבר ובמקלדת.",
  "George is already working on that screen for another chat.": "ג׳ורג׳ כבר עובד על המסך הזה בשביל שיחה אחרת.",
  "George can't see the screen now. It may be locked.": "ג׳ורג׳ לא רואה את המסך כרגע. ייתכן שהוא נעול.",
  "Windows didn't let George use the mouse or keyboard there. The app in front may be running as administrator.":
    "Windows לא איפשר לג׳ורג׳ להשתמש שם בעכבר או במקלדת. ייתכן שהאפליקציה שבחזית רצה כמנהל.",
  "Windows didn't let George see clicks and keys.": "Windows לא איפשר לג׳ורג׳ לראות לחיצות ומקשים.",

  // Mouse, keyboard and pointer
  "Couldn't press the key.": "לא הצלחתי ללחוץ על המקש.",
  "Couldn't read where the pointer is.": "לא הצלחתי לזהות איפה הסמן.",
  "Couldn't click.": "לא הצלחתי ללחוץ.",
  "Couldn't use the mouse.": "לא הצלחתי להשתמש בעכבר.",
  "Couldn't move the pointer.": "לא הצלחתי להזיז את הסמן.",
  "Couldn't type.": "לא הצלחתי להקליד.",
  "Couldn't press Return.": "לא הצלחתי ללחוץ Return.",
  "Couldn't scroll.": "לא הצלחתי לגלול.",
  "Typing into another app needs the Accessibility permission for George.": "כדי להקליד באפליקציה אחרת, ג׳ורג׳ צריך הרשאת נגישות.",
  "George needs the Accessibility permission to do that. Settings → Shortcuts.": "ג׳ורג׳ צריך הרשאת נגישות בשביל זה. הגדרות ← קיצורי מקלדת.",

  // Microphone and speech to text
  "George isn't allowed to use the microphone. Press Allow next to Microphone in George's Settings.":
    "לג׳ורג׳ אין הרשאה להשתמש במיקרופון. צריך ללחוץ ״אישור״ ליד ״מיקרופון״ בהגדרות של ג׳ורג׳.",
  "Windows has the microphone switched off for desktop apps. Switch it on in Windows Settings, under Privacy & security, Microphone.":
    "המיקרופון כבוי ב־Windows לאפליקציות שולחן עבודה. מפעילים אותו בהגדרות של Windows, תחת ״פרטיות ואבטחה״, ״מיקרופון״.",
  "George isn't allowed to use the microphone. Press Allow next to Microphone in George's Settings, Mac control.":
    "לג׳ורג׳ אין הרשאה להשתמש במיקרופון. צריך ללחוץ ״אישור״ ליד ״מיקרופון״ בהגדרות של ג׳ורג׳, תחת שליטה ב־Mac.",
  "A recording is already active": "כבר מתבצעת הקלטה",
  "no microphone found": "לא נמצא מיקרופון",
  "not recording": "אין הקלטה פעילה",
  "nothing recorded": "לא הוקלט כלום",
  "The recording is empty.": "ההקלטה ריקה.",
  "Add a Gemini API key in Settings.": "צריך להוסיף מפתח API של Gemini בהגדרות.",
  "Gemini sent an answer that can't be read.": "Gemini שלח תשובה שאי אפשר לקרוא.",
  "Whisper sent an answer that can't be read.": "Whisper שלח תשובה שאי אפשר לקרוא.",

  // Whisper models
  "A model is already downloading. Wait for it, or stop it first.": "כבר יורד מודל. צריך לחכות לו, או לעצור אותו קודם.",
  cancelled: "בוטל",
  "The download was cut off. Press download again to continue it.": "ההורדה נקטעה. אפשר ללחוץ שוב על הורדה כדי להמשיך.",
  "What came down isn't a model. Check the internet connection and try again.": "מה שירד אינו מודל. כדאי לבדוק את החיבור לאינטרנט ולנסות שוב.",
  "That model isn't downloaded yet.": "המודל הזה עדיין לא הורד.",
  "whisper.cpp isn't installed.": "whisper.cpp לא מותקן.",
  "The speech model couldn't be loaded. Remove it in Settings, Listening, and download it again.": "לא הצלחתי לטעון את מודל הדיבור. אפשר להסיר אותו בהגדרות, האזנה, ולהוריד שוב.",
  "whisper.cpp stopped while loading the model.": "whisper.cpp נעצר בזמן טעינת המודל.",
  "whisper.cpp took too long to load the model.": "ל־whisper.cpp לקח יותר מדי זמן לטעון את המודל.",
  "Couldn't reach the download server. Check the internet connection.": "אין גישה לשרת ההורדות. כדאי לבדוק את החיבור לאינטרנט.",

  // Natural voices
  "It's already being installed.": "זה כבר בהתקנה.",
  "It's being installed. Stop that first.": "זה בהתקנה כרגע. צריך לעצור את זה קודם.",
  "It was installed, but said nothing.": "זה הותקן, אבל לא השמיע כלום.",
  "What came down isn't what was expected. Check the internet connection and try again.": "מה שירד אינו מה שציפינו לו. כדאי לבדוק את החיבור לאינטרנט ולנסות שוב.",
  "What came down couldn't be unpacked. Try again.": "לא הצלחתי לפתוח את מה שירד. כדאי לנסות שוב.",
  "The voice didn't start.": "הקול לא הופעל.",
  "The voice stopped answering. Try again.": "הקול הפסיק להגיב. כדאי לנסות שוב.",
  "The voice couldn't say that.": "הקול לא הצליח להגיד את זה.",

  // Install, permissions and keys
  "The install didn't finish. The lines above say why.": "ההתקנה לא הסתיימה. השורות למעלה מסבירות למה.",
  "Couldn't open the settings.": "לא הצלחתי לפתוח את ההגדרות.",
  "George can't keep a key for that agent.": "ג׳ורג׳ לא יכול לשמור מפתח לסוכן הזה.",
  "That doesn't look like a key: it has spaces in it.": "זה לא נראה כמו מפתח: יש בו רווחים.",
  "There's no key to check.": "אין מפתח לבדוק.",
  "George can't check a key for that agent.": "ג׳ורג׳ לא יכול לבדוק מפתח לסוכן הזה.",
  "couldn't open it": "לא הצלחתי לפתוח את זה",

  // Pages and pictures
  "That page isn't here any more.": "העמוד הזה כבר לא כאן.",
  "That picture isn't there any more.": "התמונה הזו כבר לא שם.",

  // Phone
  "This PC isn't on a network. Connect it to the Wi-Fi your phone is on, or to Tailscale, then try again.":
    "המחשב הזה לא מחובר לרשת. צריך לחבר אותו לרשת ה־Wi-Fi שהטלפון מחובר אליה, או ל־Tailscale, ולנסות שוב.",
  "{name} isn't signed in on this {computer}. Open {terminal}, run `{command}` and sign in. Then send the message again.":
    "{name} לא מחובר ב־{computer} הזה. צריך לפתוח את {terminal}, להריץ `{command}` ולהתחבר. אחר כך לשלוח את ההודעה שוב.",
  "This version of {name} is too old for George. Open {terminal} and run `{update}`, then quit George and open it again.":
    "הגרסה הזו של {name} ישנה מדי בשביל ג׳ורג׳. צריך לפתוח את {terminal} ולהריץ `{update}`, ואז לצאת מג׳ורג׳ ולפתוח אותו מחדש.",
  "This Mac isn't on a network. Connect it to the Wi-Fi your phone is on, or to Tailscale, then try again.":
    "ה־Mac הזה לא מחובר לרשת. צריך לחבר אותו לרשת ה־Wi-Fi שהטלפון מחובר אליה, או ל־Tailscale, ולנסות שוב.",
  "The phone isn't connected.": "הטלפון לא מחובר.",
  "The phone isn't connected. Open George on it, and see that both are on the same Wi-Fi.": "הטלפון לא מחובר. צריך לפתוח בו את ג׳ורג׳ ולוודא ששניהם על אותה רשת Wi-Fi.",
  "The phone went away.": "הטלפון התנתק.",
  "The George app on the phone is too old for this. Update it, then try again.": "אפליקציית ג׳ורג׳ בטלפון ישנה מדי בשביל זה. צריך לעדכן אותה ולנסות שוב.",
  "Nobody answered on the phone.": "אף אחד לא ענה בטלפון.",

  // Recording a routine
  "Already recording.": "כבר מקליט.",
  "Not recording.": "לא מקליט.",
  "Already stopping.": "כבר עוצר.",

  // Updates
  "It's already looking.": "כבר מחפש.",
  "There are no releases to update to yet.": "עדיין אין גרסאות לעדכן אליהן.",
  "Couldn't reach GitHub. Check the internet connection.": "אין גישה ל־GitHub. כדאי לבדוק את החיבור לאינטרנט.",
  "The answer from GitHub was cut off.": "התשובה מ־GitHub נקטעה.",
  "What GitHub has isn't signed as George's releases are, so it was left alone.": "מה שיש ב־GitHub לא חתום כמו הגרסאות של ג׳ורג׳, אז הוא לא נגע בו.",
  "The new version that came isn't the one that was released, so it was thrown away.": "הגרסה החדשה שהגיעה אינה זו ששוחררה, ולכן נמחקה.",
  "George isn't running from an app bundle.": "ג׳ורג׳ לא רץ מתוך חבילת אפליקציה.",
  "The waiting update isn't signed by whoever made this George, so it wasn't installed.": "העדכון שממתין לא חתום על ידי מי שיצר את ג׳ורג׳ הזה, ולכן לא הותקן.",
  "The new version that came isn't signed as it should be, so it was thrown away.": "הגרסה החדשה שהגיעה לא חתומה כמו שצריך, ולכן נמחקה.",
  "The update that was fetched has changed since, so it wasn't installed.": "העדכון שהורד השתנה מאז, ולכן לא הותקן.",
  // Filled in by Rust with format!; read back through FILLED in src/i18n/index.ts.
  "Opened {app}": "נפתח: {app}",
  "Opened the tab {title}": "נפתחה הלשונית {title}",
  "Pressed {name}": "נלחץ: {name}",
  "Recording without {first}. Allow it for George under Privacy & Security to include it next time.": "מקליט בלי {first}. כדי שזה ייכלל בפעם הבאה, צריך לאשר את זה לג׳ורג׳ ב״פרטיות ואבטחה״.",
  "Recording without {first} and {second}. Allow it for George under Privacy & Security to include it next time.": "מקליט בלי {first} ובלי {second}. כדי שזה ייכלל בפעם הבאה, צריך לאשר את זה לג׳ורג׳ ב״פרטיות ואבטחה״.",
  "screenshots (Screen Recording)": "צילומי מסך (הקלטת מסך)",
  "the names of what you click (Accessibility)": "שמות מה שלוחצים עליו (נגישות)",
};
