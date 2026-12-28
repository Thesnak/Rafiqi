<div dir="rtl">

# خلّي رفيقي بشكلك

[English](own-look.md)

رفيقي ممكن يبقى شبهك، أو شبه أي حد ترسمه. هتعمل سبع صور بأي أداة بتاخد صورة وكلام (Google Flow أو ChatGPT أو Gemini أو غيرهم)، وتحطهم في فولدر، وهو يقصّ الحركات لوحده.

![أربع خطوات: صورة الوقوف، باقي الحركات، الفولدر، خلاص](pictures/look/steps-ar.jpg)

## الخطوات

1. افتح **الإعدادات ← النوافذ المنبثقة** وانزل لحد كارت صور رفيقي. قدام كل حركة زرار **انسخ البرومبت**. ونفس البرومبتات موجودة تحت.

   ![كارت شكل رفيقي في الإعدادات](pictures/look/settings.png)

2. **ابدأ بصورة الوقوف.** ارفق صورة واضحة ليك، والصق أول برومبت، واكتب لبسك مكان `[Describe the clothes here …]`. جرّب لحد ما يعجبك الوش والطول، لأن باقي الصور هتمشي وراها.
3. **اعمل الست حركات الباقية.** مع كل واحدة ارفق صورة الوقوف الأول، وصورتك بعدها عشان الوش يفضل شبهك، والصق البرومبت بتاعها. اختار مقاس عريض زي 16:9.
4. **احفظ كل صورة باسمها**: `idle` و`walk` و`wave` و`talk` و`celebrate` و`read` و`desk`، والامتداد `png` أو `jpg` أو `webp`.
5. دوس **افتح فولدر الصور** وحطّهم فيه (الفولدر اسمه `data\rafiqi` جنب البرنامج).
6. ارجع لشباك الإعدادات واستنى كام ثانية. هيقصّ الحركات ويشيل الخلفية ويتحرك.

![الحركات بعد القص وهي شغالة](pictures/look/result.webp)

مش لازم السبعة كلهم: الحركة الناقصة بيعملها بتحريك صورة الوقوف شوية. وزرار **ارجع لرفيقي الأصلي** بيرجّع الشكل الأول، وصورك بتفضل محفوظة في فولدر اسمه `old-1`.

## البرومبتات

سيبهم بالإنجليزي زي ما هم، الأدوات بتفهمهم أحسن.

### 1. الوقوف: `idle`

ارفق: صورتك.

![الوقوف](pictures/look/idle.jpg)

</div>

```text
Full-body 2D cartoon mascot of the person in the attached photo, flattering and clearly recognisable: same face shape, hair and hairline, eyebrows, eyes, nose, beard if there is one, and skin tone. Tall heroic proportions: small head, about one seventh of the height, long legs, broad shoulders, narrow waist, fit and athletic, never short, never chubby. [Describe the clothes here, for example: a fitted navy suit, a light blue shirt with open collar, a black belt, black leather shoes and a wristwatch.] Standing relaxed, facing the viewer, a warm friendly smile. Whole body visible from hair to shoes, centered with margin all around. Portrait image. Bold clean dark outlines, flat colours with soft shading. Plain solid pure magenta (#FF00FF) background, no shadow, no floor line, no pink on the character, no text, no numbers, no frames or borders.
```

<div dir="rtl">

### 2. المشي: `walk`

ارفق: صورة الوقوف، وبعدها صورتك.

![المشي](pictures/look/walk.jpg)

</div>

```text
Animation sprite sheet of exactly the same cartoon character as in the first attached picture, redrawn in the identical art style: same face, hair, clothes, colours, outlines, and exactly the same tall proportions, never shorter, never chubbier. If a second picture is attached, it is a photo, only to keep the face true. One single horizontal row of 8 small whole figures, evenly spaced with wide empty gaps, none touching or overlapping, all drawn at the same scale on the same invisible ground line. He walks to the RIGHT, seen from the side in profile: 8 consecutive frames of one smooth looping walk cycle (contact, down, passing, up, then the same with the other leg), arms swinging opposite to the legs, relaxed smile. Whole body visible in each. Bold clean dark outlines, flat colours with soft shading. Plain solid pure magenta (#FF00FF) background, no shadow, no floor line, no pink on the character, no text, no numbers, no frames or borders.
```

<div dir="rtl">

### 3. السلام: `wave`

ارفق: صورة الوقوف، وبعدها صورتك.

![السلام](pictures/look/wave.jpg)

</div>

```text
Animation sprite sheet of exactly the same cartoon character as in the first attached picture, redrawn in the identical art style: same face, hair, clothes, colours, outlines, and exactly the same tall proportions, never shorter, never chubbier. If a second picture is attached, it is a photo, only to keep the face true. One single horizontal row of 8 small whole figures, evenly spaced with wide empty gaps, none touching or overlapping, all drawn at the same scale on the same invisible ground line. He faces the viewer with his feet planted and waves hello: 8 consecutive frames of one smooth looping wave with one raised hand, the hand moving left and right, cheerful smile, the other arm relaxed at his side. Whole body visible in each. Bold clean dark outlines, flat colours with soft shading. Plain solid pure magenta (#FF00FF) background, no shadow, no floor line, no pink on the character, no text, no numbers, no frames or borders.
```

<div dir="rtl">

### 4. الكلام: `talk`

ارفق: صورة الوقوف، وبعدها صورتك.

![الكلام](pictures/look/talk.jpg)

</div>

```text
Animation sprite sheet of exactly the same cartoon character as in the first attached picture, redrawn in the identical art style: same face, hair, clothes, colours, outlines, and exactly the same tall proportions, never shorter, never chubbier. If a second picture is attached, it is a photo, only to keep the face true. One single horizontal row of 8 small whole figures, evenly spaced with wide empty gaps, none touching or overlapping, all drawn at the same scale on the same invisible ground line. He faces the viewer with his feet planted and talks in a friendly way: 8 consecutive frames of a smooth loop, his mouth opening and closing and one hand gesturing gently in front of his chest, elbows close to the body. Whole body visible in each. Bold clean dark outlines, flat colours with soft shading. Plain solid pure magenta (#FF00FF) background, no shadow, no floor line, no pink on the character, no text, no numbers, no frames or borders.
```

<div dir="rtl">

### 5. الاحتفال: `celebrate`

ارفق: صورة الوقوف، وبعدها صورتك.

![الاحتفال](pictures/look/celebrate.jpg)

</div>

```text
Animation sprite sheet of exactly the same cartoon character as in the first attached picture, redrawn in the identical art style: same face, hair, clothes, colours, outlines, and exactly the same tall proportions, never shorter, never chubbier. If a second picture is attached, it is a photo, only to keep the face true. One single horizontal row of 8 small whole figures, evenly spaced with wide empty gaps, none touching or overlapping, all drawn at the same scale on the same invisible ground line. He faces the viewer and celebrates: 8 consecutive frames of one smooth looping joyful jump: standing, crouching, jumping up with both arms raised high, at the top with his feet well above the ground, coming down, landing. Big happy smile, no confetti. Whole body visible in each. Bold clean dark outlines, flat colours with soft shading. Plain solid pure magenta (#FF00FF) background, no shadow, no floor line, no pink on the character, no text, no numbers, no frames or borders.
```

<div dir="rtl">

### 6. القراءة: `read`

ارفق: صورة الوقوف، وبعدها صورتك.

![القراءة](pictures/look/read.jpg)

</div>

```text
Animation sprite sheet of exactly the same cartoon character as in the first attached picture, redrawn in the identical art style: same face, hair, clothes, colours, outlines, and exactly the same tall proportions, never shorter, never chubbier. If a second picture is attached, it is a photo, only to keep the face true. One single horizontal row of 4 small whole figures, evenly spaced with wide empty gaps, none touching or overlapping, all drawn at the same scale on the same invisible ground line. He sits cross-legged on the ground facing the viewer, calmly reading a dark green book held open in both hands in front of his chest, looking down at it: 4 nearly identical consecutive frames of a quiet loop, only his eyes and head move slightly and once he blinks. No carpet, no letters on the book. Whole body visible in each. Bold clean dark outlines, flat colours with soft shading. Plain solid pure magenta (#FF00FF) background, no shadow, no floor line, no pink on the character, no text, no numbers, no frames or borders.
```

<div dir="rtl">

### 7. المكتب: `desk`

ارفق: صورة الوقوف، وبعدها صورتك.

![المكتب](pictures/look/desk.jpg)

</div>

```text
Animation sprite sheet of exactly the same cartoon character as in the first attached picture, redrawn in the identical art style: same face, hair, clothes, colours, outlines, and exactly the same tall proportions, never shorter, never chubbier. If a second picture is attached, it is a photo, only to keep the face true. One single horizontal row of 4 small whole figures, evenly spaced with wide empty gaps, none touching or overlapping, all drawn at the same scale on the same invisible ground line. Seen from the side, facing right, he sits on a simple black office chair at a small narrow wooden desk and types on an open grey laptop: 4 nearly identical consecutive frames of a quiet typing loop, only his hands and head move slightly. Whole chair and desk visible; the background shows between the legs of the chair and under the desk too. Whole body visible in each. Bold clean dark outlines, flat colours with soft shading. Plain solid pure magenta (#FF00FF) background, no shadow, no floor line, no pink on the character, no text, no numbers, no frames or borders.
```

<div dir="rtl">

## لو حاجة مش مظبوطة

| اللي ظاهر | الحل |
|---|---|
| قصير أو تخين | اعمل صورة الوقوف تاني، لأن باقي الحركات بتتنقل منها |
| حركة مش ظاهرة، أو الصف كله ظاهر | الأشكال لازقة في بعض أو الخلفية مش سادة. اعمل الصورة دي تاني واختار واحدة المسافات فيها واضحة |
| فيه خروم أو حواف بمبي | في لبسه لون بمبي أو فوشيا. غيّر اللون، أو اطلب خلفية خضرا سادة (`#00FF00`) في كل البرومبتات |
| الوش بيتغير من حركة للتانية | ارفق صورة الوقوف الأول وصورتك بعدها كل مرة |

استخدم صورتك أنت، أو صورة حد موافق. الصور اللي بترفعها لأي أداة بتروح للخدمة دي. رفيقي نفسه مش بيبعت حاجة، وصوره بتفضل على جهازك.

</div>
