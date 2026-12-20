window.I18N = {
  ar: {
    dir: "rtl",
    add_url: "إضافة رابط", resume: "استكمال", stop: "إيقاف", stop_all: "إيقاف الكل", resume_all: "استكمال الكل",
    delete: "حذف", delete_completed: "حذف المكتملة", video: "تحميل فيديو", scheduler: "الجدولة", options: "الإعدادات",
    browser: "إضافة المتصفح", open_folder: "فتح المجلد",
    cat_all: "كل التحميلات", cat_unfinished: "غير مكتملة", cat_finished: "مكتملة", cat_queue: "قائمة الانتظار",
    cat_compressed: "مضغوطة", cat_documents: "مستندات", cat_music: "صوتيات", cat_programs: "برامج", cat_video: "فيديو", cat_general: "عام",
    col_name: "اسم الملف", col_size: "الحجم", col_status: "الحالة", col_eta: "الوقت المتبقي", col_speed: "السرعة", col_date: "تاريخ الإضافة",
    st_queued: "في الانتظار", st_downloading: "جاري التحميل", st_paused: "متوقف", st_completed: "اكتمل", st_failed: "فشل",
    empty: "لا توجد تحميلات بعد. اضغط «إضافة رابط» أو حمّل أي ملف من المتصفح بعد تثبيت الإضافة.",
    filter_on: "فلتر المحتوى الإباحي مفعّل", active: "نشط", total_speed: "السرعة الكلية",
    url: "الرابط", save_to: "حفظ في", file_name: "اسم الملف", size: "الحجم", unknown: "غير معروف",
    resumable: "يدعم الاستكمال", not_resumable: "لا يدعم الاستكمال (لو توقف هيبدأ من الأول)",
    start_download: "ابدأ التحميل", download_later: "تحميل لاحقاً", cancel: "إلغاء", browse: "اختيار…", ok: "موافق", save: "حفظ", close: "إغلاق",
    checking: "جاري فحص الرابط…", enter_url: "الصق رابط الملف هنا", next: "التالي",
    file_info: "معلومات التحميل", connections: "الاتصالات", open: "فتح", open_file: "فتح الملف", copy_url: "نسخ الرابط",
    del_title: "حذف التحميل", del_confirm: "هل تريد حذف التحميلات المحددة من القائمة؟", del_disk: "احذف الملف من الجهاز أيضاً",
    video_title: "تحميل فيديو من صفحة", video_page: "رابط صفحة الفيديو (يوتيوب أو غيره)", quality: "الجودة",
    q_best: "أفضل جودة متاحة", q_audio: "صوت فقط",
    ytdlp_missing: "تحميل الفيديو من المواقع يحتاج أداة yt-dlp المجانية (حوالي 18 ميجا). تحميلها الآن؟",
    ytdlp_install: "تحميل الأداة", ytdlp_installing: "جاري تحميل الأداة…", ytdlp_ok: "الأداة جاهزة",
    no_ffmpeg: "ملاحظة: بدون ffmpeg هيتم تحميل أفضل جودة متاحة كملف واحد (غالباً 720p). لأعلى جودة ضع ffmpeg.exe في مجلد الأدوات.",
    settings_title: "الإعدادات", s_folder: "مجلد التحميل", s_categories: "تقسيم التحميلات لمجلدات حسب النوع",
    s_connections: "عدد الاتصالات لكل ملف", s_concurrent: "عدد التحميلات في نفس الوقت", s_speed: "حد السرعة (كيلوبايت/ث، 0 = بدون حد)",
    s_tray: "عند الإغلاق يفضل البرنامج شغال جنب الساعة", s_ask: "اعرض نافذة التأكيد قبل التحميل من المتصفح",
    s_language: "اللغة", s_video: "جودة الفيديو الافتراضية",
    sched_title: "جدولة التحميل", sched_enable: "تفعيل الجدولة", sched_start: "ابدأ التحميل الساعة", sched_stop: "أوقف التحميل الساعة (اختياري)",
    sched_after: "بعد انتهاء كل التحميلات", sched_none: "لا تفعل شيئاً", sched_shutdown: "أطفئ الجهاز",
    sched_note: "الجدولة بتشغّل كل التحميلات المتوقفة في الوقت المحدد. لازم البرنامج يكون مفتوح (ممكن يكون جنب الساعة).",
    shutdown_soon: "التحميلات انتهت. الجهاز هيطفي خلال دقيقتين.", shutdown_cancel: "إلغاء الإطفاء",
    blocked_title: "تم منع التحميل",
    terms_title: "شروط الاستخدام وإبراء الذمة",
    terms_body: `<p><b>بسم الله الرحمن الرحيم</b></p>
<p>هذا البرنامج مجاني بالكامل ومفتوح المصدر، ومخصّص لتحميل الملفات المباحة والنافعة فقط.</p>
<p>باستخدامك للبرنامج فأنت تتعهّد:</p>
<ol><li>ألّا تستخدمه فيما لا يرضي الله سبحانه وتعالى، ولا في تحميل أو نشر أي محتوى محرّم أو إباحي أو مسيء.</li>
<li>ألّا تستخدمه في تحميل محتوى محمي بحقوق الملكية بدون إذن أصحابه، أو بما يخالف القوانين وشروط المواقع.</li>
<li>أن مسؤولية ما تحمّله تقع عليك وحدك.</li></ol>
<p>البرنامج يمنع تلقائياً تحميل المحتوى الإباحي ويعرض رسالة بسبب المنع.</p>
<p>مطوّر البرنامج بريء الذمة أمام الله ثم أمام الناس من أي استخدام مخالف لما سبق.</p>
<p class="ayah">﴿وَتَعَاوَنُوا عَلَى الْبِرِّ وَالتَّقْوَىٰ ۖ وَلَا تَعَاوَنُوا عَلَى الْإِثْمِ وَالْعُدْوَانِ﴾</p>`,
    terms_check: "قرأت الشروط وأتعهّد بالالتزام بها", terms_accept: "أوافق وأبدأ الاستخدام", terms_exit: "لا أوافق (خروج)",
    ext_title: "إضافة المتصفح", ext_body: `<p>الإضافة بتخلي البرنامج يلتقط أي تحميل من Chrome أو Edge تلقائياً، وبتظهر زرار «تحميل هذا الفيديو» فوق الفيديوهات.</p>
<ol><li>نزّل ملف <b>turbo-download-extension.zip</b> من صفحة الإصدارات على GitHub وفك الضغط.</li>
<li>افتح <code>chrome://extensions</code> (أو <code>edge://extensions</code>).</li>
<li>فعّل <b>Developer mode</b> (وضع المطوّر) من أعلى الصفحة.</li>
<li>اضغط <b>Load unpacked</b> واختار المجلد اللي فكيت الضغط فيه.</li></ol>
<p>طول ما البرنامج مفتوح، أي تحميل من المتصفح هيتحول له.</p>`,
    status_bridge: "يستقبل من المتصفح على المنفذ",
    eta_s: "ث", eta_m: "د", eta_h: "س",
    retry: "إعادة المحاولة", added: "تمت الإضافة", invalid_url: "الرابط غير صحيح",
    seg_title: "تقدّم الاتصالات",
    pl_hint: "تقدر تحط رابط فيديو واحد أو رابط قائمة تشغيل (Playlist) كاملة.",
    pl_reading: "جاري قراءة الرابط…", pl_title: "قائمة تشغيل", pl_untitled: "بدون عنوان", pl_videos: "فيديو",
    pl_all: "اختيار الكل", pl_none: "إلغاء الكل", pl_folder: "احفظ الفيديوهات في مجلد باسم القائمة",
    pl_blocked: "محظور", pl_blocked_note: "الفيديوهات المعلَّمة «محظور» مش هتتحمّل لأنها مصنّفة كمحتوى غير لائق.",
    pl_only_this: "الفيديو ده بس",
  },
  en: {
    dir: "ltr",
    add_url: "Add URL", resume: "Resume", stop: "Stop", stop_all: "Stop all", resume_all: "Resume all",
    delete: "Delete", delete_completed: "Delete completed", video: "Video", scheduler: "Scheduler", options: "Options",
    browser: "Browser extension", open_folder: "Open folder",
    cat_all: "All downloads", cat_unfinished: "Unfinished", cat_finished: "Finished", cat_queue: "Queue",
    cat_compressed: "Compressed", cat_documents: "Documents", cat_music: "Music", cat_programs: "Programs", cat_video: "Video", cat_general: "General",
    col_name: "File name", col_size: "Size", col_status: "Status", col_eta: "Time left", col_speed: "Speed", col_date: "Added",
    st_queued: "Queued", st_downloading: "Downloading", st_paused: "Paused", st_completed: "Complete", st_failed: "Failed",
    empty: "No downloads yet. Click “Add URL”, or download any file in your browser after installing the extension.",
    filter_on: "Adult-content filter on", active: "active", total_speed: "Total speed",
    url: "Address", save_to: "Save to", file_name: "File name", size: "Size", unknown: "Unknown",
    resumable: "Resume supported", not_resumable: "Resume not supported (restarts if stopped)",
    start_download: "Start download", download_later: "Download later", cancel: "Cancel", browse: "Browse…", ok: "OK", save: "Save", close: "Close",
    checking: "Checking the address…", enter_url: "Paste the file address here", next: "Next",
    file_info: "Download file info", connections: "Connections", open: "Open", open_file: "Open file", copy_url: "Copy address",
    del_title: "Delete download", del_confirm: "Remove the selected downloads from the list?", del_disk: "Also delete the file from disk",
    video_title: "Download video from a page", video_page: "Video page address (YouTube or other)", quality: "Quality",
    q_best: "Best available", q_audio: "Audio only",
    ytdlp_missing: "Downloading videos from sites needs the free yt-dlp tool (about 18 MB). Download it now?",
    ytdlp_install: "Get the tool", ytdlp_installing: "Downloading the tool…", ytdlp_ok: "Tool ready",
    no_ffmpeg: "Note: without ffmpeg the best single-file quality is used (often 720p). For the highest quality put ffmpeg.exe in the tools folder.",
    settings_title: "Options", s_folder: "Download folder", s_categories: "Sort downloads into folders by type",
    s_connections: "Connections per file", s_concurrent: "Downloads at the same time", s_speed: "Speed limit (KB/s, 0 = none)",
    s_tray: "Keep running in the tray when closed", s_ask: "Show a confirmation window for browser downloads",
    s_language: "Language", s_video: "Default video quality",
    sched_title: "Scheduler", sched_enable: "Enable scheduler", sched_start: "Start downloading at", sched_stop: "Stop downloading at (optional)",
    sched_after: "When all downloads finish", sched_none: "Do nothing", sched_shutdown: "Shut down the computer",
    sched_note: "At the set time all stopped downloads start. The program must be running (the tray is fine).",
    shutdown_soon: "Downloads finished. The computer will shut down in 2 minutes.", shutdown_cancel: "Cancel shutdown",
    blocked_title: "Download blocked",
    terms_title: "Terms of use and disclaimer",
    terms_body: `<p>This program is completely free and open source. It is meant for downloading permitted, useful files only.</p>
<p>By using it you agree:</p>
<ol><li>Not to use it for anything that displeases God, and not to download or share any forbidden, pornographic or offensive content.</li>
<li>Not to download copyrighted material without the owner's permission, or in breach of the law or of a website's terms.</li>
<li>That you alone are responsible for what you download.</li></ol>
<p>The program automatically blocks adult content and shows a message explaining why.</p>
<p>The developer is not responsible for any use that breaks these terms.</p>`,
    terms_check: "I have read the terms and I agree to keep them", terms_accept: "I agree, start", terms_exit: "I don't agree (exit)",
    ext_title: "Browser extension", ext_body: `<p>The extension sends every download from Chrome or Edge to this program and puts a “Download this video” button over videos.</p>
<ol><li>Download <b>turbo-download-extension.zip</b> from the Releases page on GitHub and unzip it.</li>
<li>Open <code>chrome://extensions</code> (or <code>edge://extensions</code>).</li>
<li>Turn on <b>Developer mode</b> at the top of the page.</li>
<li>Click <b>Load unpacked</b> and choose the unzipped folder.</li></ol>
<p>While this program is open, browser downloads go to it.</p>`,
    status_bridge: "Listening to the browser on port",
    eta_s: "s", eta_m: "m", eta_h: "h",
    retry: "Retry", added: "Added", invalid_url: "Invalid address",
    seg_title: "Connection progress",
    pl_hint: "You can paste one video link or a whole playlist link.",
    pl_reading: "Reading the link…", pl_title: "Playlist", pl_untitled: "Untitled", pl_videos: "videos",
    pl_all: "Select all", pl_none: "Select none", pl_folder: "Save the videos in a folder named after the playlist",
    pl_blocked: "Blocked", pl_blocked_note: "Videos marked “Blocked” will not be downloaded because they are classified as inappropriate.",
    pl_only_this: "Only this video",
  },
};
