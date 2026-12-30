# مراجعة شاملة من الطرف إلى الطرف — agentic-loop

- الحكم: قاعدة العمل داخل الوكيل المضيف فقط مطبقة فعليًا، مع عيوب مؤكدة متوسطة ومنخفضة.
- HEAD المراجع: `52135d18f6a2614f341df3c185f825dea71c8506` (مرشح الإصدار `026c0699187928e125239a9da8df7c9c6d29e0ee`، وHEAD الحالي تحديث وثائق STATE/RELEASE فقط).
- التاريخ: 2026-12-30.
- النطاق: المستودع كاملًا، عقد host-only، بروتوكول MCP، الوظائف، الحفظ، الأمان، جودة Rust، الاختبارات، الوثائق، الإصدار، الأداء، ورحلة المستخدم.
- إثبات عدم التعديل: `git status --short` نظيف قبل المراجعة؛ البناء والاختبارات في clone مؤقت بـ HOME وCARGO_HOME وCARGO_TARGET_DIR مؤقتة؛ التغيير الوحيد في المستودع هو هذا الملف `REVIEW_E2E.md`.

## ملخص تنفيذي

البرنامج بلا وسائط يعمل خادم MCP عبر stdio فقط، يرفض الطرفية،
و`--help`/`--version` تشخيص فقط. الأسطح المستقلة (serve،
dashboard، HTTP، SSE، auth، providers، curl، SSRF، vendor
spawning، standalone tasks، operational bench) محذوفة ومرفوضة.
لكن أدوات جديدة بلا inputSchema، وكتابة الحالة لا تُقرأ بالأداة
المقابلة، ووثائق قديمة ما زالت تصف serve. النشر محظور لغياب LICENSE.

## تتبع المتطلبات

- host-only MCP stdio: PASS — main.rs، رفض الطرفية، subcommands مرفوضة exit 2.
- initialize قبل الأدوات: PASS — اختبار adversarial ودخان MCP.
- tools/list و14 أداة: RESIDUAL — أسماء موجودة، schema ناقص لأدوات جديدة.
- ضغط السياق/المخرجات/الهيكل: PASS — اختبارات golden وbench مكتبة.
- state read/write: FAIL — الكتابة في .agentic/state.json والقراءة من STATE.md.
- plan/gate/handoff: RESIDUAL — تحقق شكل فقط، schema فارغ.
- الحفظ الذري والفساد: PASS — persist.rs واختبارات persistence.
- الأمان (traversal/symlink/أسرار): PASS بحدود — لا شبكة ولا عمليات؛ redaction نمطي.
- جودة Rust: PASS — edition 2021، صفر crates، unsafe محظور.
- الاختبارات 60: RESIDUAL — تغطية أسطح محذوفة مفسرة، فجوات MCP schema.
- الوثائق: RESIDUAL — README/ARCH محدثة، SPEC/CHANGELOG قديمة.
- الإصدار: RESIDUAL — مرشح وأثر موثقان، Linux x86_64 فقط.
- LICENSE: BLOCKER — غائب، النشر محظور.
- الأداء: NOT VERIFIED قياسًا — bench تركيبي، tokens تقديرية.

## المعمارية والتدفق

وكيل مضيف ثم MCP stdio ثم أدوات ضغط/حالة/بوابة ثم
.agentic/state.json. المضيف يملك التفكير والتحرير والتنفيذ
والموافقات ومزودي النماذج. لا مسار تشغيل آخر.

## ضوابط إيجابية موثقة

- fmt/clippy/test/build/package exit 0، 60 اختبارًا ناجحًا.
- دخان MCP: initialize ثم tools/list ثم state_read وcompress بنجاح.
- رفض serve/dashboard/bench/mcp/host/install/doctor/run.
- سلاسل binary بلا مفاتيح مزود أو TcpListener أو curl.
- unsafe صفر، unwrap/panic الإنتاج صفر (hits اختبارات/نصوص).

## النتائج

### Medium 1: inputSchema فارغ لأدوات جديدة
الدليل: `src/mcp.rs` دالة tool_schema تعيد schema فارغًا
لـ tool-output وstate-write وplan وgate وhandoff.
الأثر: المضيف لا يعرف المدخلات المطلوبة. التوصية: تعريف schema كامل.

### Medium 2: state_write لا يُقرأ بـ state_read
الدليل: الكتابة عبر persist إلى .agentic/state.json، والقراءة
من STATE.md في host_cli؛ دخان MCP كتب REVIEW-MARKER ولم يظهر.
الأثر: استرجاع الحالة بعد إعادة تشغيل المضيف مكسور جزئيًا.
التوصية: قراءة موحدة أو توثيق صريح.

### Low 1: وثائق قديمة
SPEC.md وCHANGELOG.md يصفان serve اختياريًا و0.2.0.
الأثر: التباس المبتدئ. التوصية: تحديث أو أرشفة صريحة.

### Low 2: plan/gate/handoff تحقق شكلي
يقبل goal وsteps دون فرض فعلي. الأثر: ادعاء enforcement أضعف.
التوصية: تقوية أو إعادة تسمية validate.

### Info 1: مقاييس
مصدر 3993 سطرًا، اختبارات 246 سطرًا، 59 ملفًا متعقبًا،
package 61 ملفًا. أكبر الملفات ضمن حدود معقولة للمبتدئ.

### Info 2: مرشح مقابل HEAD
STATE يذكر مرشح 026c069 وHEAD الحالي 52135d1 تحديث وثائق؛
الأثر agentic-loop-0.3.0-linux-x86_64.tar.gz بحجم 376671
وSHA-256 4a4950f2...b2a موثق في RELEASE، لم يُعد توليده هنا.

## تقييمات

- الأمان: لا شبكة/عمليات/أسرار مزود؛ مخاطر متبقية redaction
  النمطي وresource exhaustion بمدخلات ضخمة محدودة بالحدود.
- الاختبارات: 60 تثبت host layer؛ حذف اختبارات الأسطح مبرر؛
  فجوة schema واسترجاع الحالة.
- الوثائق: README/ARCH صادقة؛ SPEC/CHANGELOG متأخرة.
- الإصدار: مرشح موثق، Linux فقط، LICENSE حاجب نشر.
- الأداء: لا ادعاءات تتجاوز bench التركيبي التقديري.

## أوامر منفذة

```text
git status --short (clean) ; git rev-parse HEAD
cargo fmt --check = 0
cargo clippy --all-targets --locked --offline -- -D warnings = 0
cargo test --locked --offline = 0 (60 passed)
cargo build --release --locked --offline = 0
--help / --version = 0.3.0
removed subcommands = exit 2 each
MCP smoke initialize/list/state/compress = isError false
cargo package --list = 61 files
strings search = clean
```

## رحلة المستخدم

clone PASS، build PASS، configure داخل مضيف PASS بالوثائق،
initialize PASS، state read PASS، compress PASS، tool-output
RESIDUAL schema، state write FAIL الاسترجاع، gate RESIDUAL،
handoff RESIDUAL، restart/recover FAIL جزئيًا.

## الأحكام الثلاثة

- جاهزية الكود: READY مع عيوب متوسطة موثقة.
- جاهزية مرشح الإصدار: READY بحدود Linux x86_64.
- جاهزية النشر: BLOCKED لغياب LICENSE.

## إجراءات تالية ذات أولوية (غير منفذة)

1. إكمال inputSchema للأدوات الجديدة.
2. توحيد state read/write واسترجاع ما بعد إعادة التشغيل.
3. تحديث SPEC وCHANGELOG إلى host-only 0.3.0.
4. اختيار المالك للترخيص ثم قرار tag/publish صريح.
