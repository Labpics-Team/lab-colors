# Lab Colors для desktop JVM

`pics.lab:colors-desktop` поставляет Kotlin API и общий Rust Core. JNA загружает нативную библиотеку из JAR.

Поддержаны Windows 10+ x64/arm64, Ubuntu 20.04+ x64/arm64 и macOS 13+ arm64 с Java 17+.

## Первый экран

Скачайте `LabColors.desktop.zip` из [нативного выпуска](https://github.com/Labpics-Team/lab-colors/releases?q=colors-native) и распакуйте целиком. С JDK 17 или 21 и Gradle 8.13 запустите из распакованного каталога:

```sh
gradle -p example run
```

Нажмите **Сменить фон**. Заголовок подстраивается под цвет страницы. Обложка сохраняет синий, а подпись остаётся читаемой на нём. В `example/src/main/kotlin/example/Preview.kt` одна роль текста нанесена на две поверхности. Core подбирает краски, Swing применяет весь готовый кадр на потоке интерфейса. Для замены обложки достаточно изменить опору `cover`.

[Тема Compose Material 3 с кнопками на разных поверхностях](https://github.com/Labpics-Team/lab-colors/blob/main/docs/how-to/compose-material3.md).

## Подключить в своём проекте

Скопируйте Maven URL и координату Desktop из описания выбранного выпуска. При установке из архива укажите путь к вложенному `repository` и версию из `example/gradle.properties`.

```kotlin
repositories {
    maven { url = uri("<Maven URL>"); content { includeGroup("pics.lab") } }
    mavenCentral()
}
dependencies { implementation("pics.lab:colors-desktop:<version>") }
```

API совпадает с Android. [Декларация ролей и чтение кадра](https://github.com/Labpics-Team/lab-colors/blob/main/bindings/kotlin/README.md#использование). Ранее подготовленную программу в формате LCPW или [LCMF v1 с общей байтной координатой](https://github.com/Labpics-Team/lab-colors/blob/main/docs/reference/javascript-program.md#физическая-координата-двух-материалов) принимает `compileProgramWire`. Объекты Program и снимки освобождаются через `use` или `close`.

```kotlin
compileProgramWire(wire, 1024u).use { program ->
    program.updateObserved(1uL, listOf(31u), byteArrayOf(-1, -1, -1), 1u).use { snapshot ->
        check(snapshot.state() == "ready")
        val rgb = snapshot.outputRgb(0u)
        val opacity = snapshot.outputOpacity(0u)
    }
}
```

## Проверка из исходников

`desktop/ci/build_native.py` компилирует библиотеки и проверяет предел glibc 2.31. `package.py` объединяет библиотеки одной ревизии с одинаковым сгенерированным API.

Для проверки на своём компьютере выполните `python bindings/kotlin/desktop/ci/test_consumer.py <каталог SDK> <новый каталог>`. Скрипт собирает внешнее Kotlin-приложение через Gradle и запускает его с установленным SDK. Оно проверяет историю Program, байтовый эталон V3, цвета на разных фонах, отчёты, атомарный отказ и исключение обработчика, повторный вход и освобождение ресурсов.

В CI Gradle один раз разрешает зависимости этого приложения из Maven и собирает `distZip` с JAR и скриптами запуска для Windows и Unix. Сборка сверяет установленный JAR с JAR из архива SDK. На каждой из пяти платформ CI проверяет SHA-256 приложения, запускает его на Java 17 и сверяет платформу, определённую JNA, со строкой матрицы.

[Пример Java2D](https://github.com/Labpics-Team/lab-colors/blob/main/bindings/kotlin/desktop/consumer/src/main/kotlin/consumer/Composition.kt) рисует возвращённые `matchComposition` подложку и покрытия в `BufferedImage`. Та же команда проверки сравнивает фактические пиксели эталона, обычного и выбранного материалов и проверяет результат при смене оси градиента.

На Windows x64 с JDK 21 при доле 0,375 обычный кадр отличался во всех
94 883 пикселях от эталона, а выбранный совпал во всех. При замене доли на
1/1024 на той же установке оба кадра совпали с эталоном. Различие команд
source-over само по себе не определяет, различит ли их данный rasterizer.
