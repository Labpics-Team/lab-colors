# Lab Colors для desktop JVM

`pics.lab:colors-desktop` поставляет Kotlin Program API и общий Rust runtime. JNA автоматически загружает библиотеку из JAR; Rust, `jna.library.path` и ручное копирование DLL не нужны.

Поддержаны Windows 10+ x64/arm64, Ubuntu 20.04+ x64/arm64, macOS 13+ arm64; Java 17+. Архив `LabColors.desktop.zip` содержит Maven-репозиторий. Версия `<coreVersion>-<sourceCommit>` записана в `desktop-release-manifest.json`; разные ревизии не заменяют уже выданные координаты.

```kotlin
repositories { maven { url = uri("path/to/extracted/repository") }; mavenCentral() }
dependencies { implementation("pics.lab:colors-desktop:<version>") }
```

API совпадает с Android. Начните с [декларации ролей, изменения фона и чтения кадра](../README.md#использование). Ранее подготовленную программу в формате LCPW или [LCMF v1 с общей байтной координатой](../../../docs/reference/javascript-program.md#физическая-координата-двух-материалов) принимает `compileProgramWire`. Обновления с host-callback применяют контекст и связанные краски вместе. Объекты Program и снимки освобождаются через `use` или `close`.

```kotlin
compileProgramWire(wire, 1024u).use { program ->
    program.updateObserved(1uL, listOf(31u), byteArrayOf(-1, -1, -1), 1u).use { snapshot ->
        check(snapshot.state() == "ready")
        val rgb = snapshot.outputRgb(0u)
        val opacity = snapshot.outputOpacity(0u)
    }
}
```

`desktop/ci/build_native.py` компилирует библиотеки и проверяет предел glibc 2.31. `package.py` объединяет библиотеки одной ревизии с одинаковым сгенерированным API.

Для проверки на своём компьютере выполните `python bindings/kotlin/desktop/ci/test_consumer.py <каталог SDK> <новый каталог>`. Скрипт собирает внешнее Kotlin-приложение через Gradle и запускает его с установленным SDK. Оно проверяет историю Program, байтовый эталон V3, цвета на разных фонах, отчёты, атомарный отказ и исключение обработчика, повторный вход и освобождение ресурсов.

В CI Gradle один раз разрешает зависимости этого приложения из Maven и собирает `distZip` с JAR и скриптами запуска для Windows и Unix. Сборка сверяет установленный JAR с JAR из архива SDK. На каждой из пяти платформ CI проверяет SHA-256 приложения, запускает его на Java 17 и сверяет платформу, определённую JNA, со строкой матрицы.

[Пример Java2D](consumer/src/main/kotlin/consumer/Composition.kt) рисует возвращённые `matchComposition` подложку и покрытия в `BufferedImage`. Та же команда проверки сравнивает фактические пиксели эталона, обычного и выбранного материалов и проверяет результат при смене оси градиента.

На Windows x64 с JDK 21 при доле 0,375 обычный кадр отличался во всех
94 883 пикселях от эталона, а выбранный совпал во всех. При замене доли на
1/1024 на той же установке оба кадра совпали с эталоном. Различие команд
source-over само по себе не определяет, различит ли их данный rasterizer.
