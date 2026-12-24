package screens

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.dp

/** The Laravel logo the web pages' `AppLogoIcon` draws. */
val LaravelLogo: ImageVector by lazy {
    ImageVector.Builder("LaravelLogo", 36.dp, 37.8.dp, 40f, 42f).apply {
        addPath(
            PathParser().parsePathString(
                "M17.2 5.63325L8.6 0.855469L0 5.63325V32.1434L16.2 41.1434L32.4 32.1434V23.699L40 19.4767V9.85547L31.4 5.07769L22.8 9.85547V18.2999L17.2 21.411V5.63325ZM38 18.2999L32.4 21.411V15.2545L38 12.1434V18.2999ZM36.9409 10.4439L31.4 13.5221L25.8591 10.4439L31.4 7.36561L36.9409 10.4439ZM24.8 18.2999V12.1434L30.4 15.2545V21.411L24.8 18.2999ZM23.8 20.0323L29.3409 23.1105L16.2 30.411L10.6591 27.3328L23.8 20.0323ZM7.6 27.9212L15.2 32.1434V38.2999L2 30.9666V7.92116L7.6 11.0323V27.9212ZM8.6 9.29991L3.05913 6.22165L8.6 3.14339L14.1409 6.22165L8.6 9.29991ZM30.4 24.8101L17.2 32.1434V38.2999L30.4 30.9666V24.8101ZM9.6 11.0323L15.2 7.92117V22.5221L9.6 25.6333V11.0323Z",
            ).toNodes(),
            pathFillType = PathFillType.EvenOdd,
            fill = SolidColor(Color.Black),
        )
    }.build()
}

/** The few Lucide icons the web pages use, drawn from the same 24×24 outlines. */
object Lucide {
    val sun by lazy {
        icon(
            "M16 12a4 4 0 1 1 -8 0a4 4 0 1 1 8 0",
            "M12 2v2", "M12 20v2", "M4.93 4.93l1.41 1.41", "M17.66 17.66l1.41 1.41",
            "M2 12h2", "M20 12h2", "M6.34 17.66l-1.41 1.41", "M19.07 4.93l-1.41 1.41",
        )
    }
    val moon by lazy { icon("M12 3a6 6 0 0 0 9 9a9 9 0 1 1 -9 -9Z") }
    val monitor by lazy { icon("M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2H4a2 2 0 0 1 -2 -2V5a2 2 0 0 1 2 -2z", "M8 21h8", "M12 17v4") }
    val logOut by lazy { icon("M16 17l5 -5l-5 -5", "M21 12H9", "M9 21H5a2 2 0 0 1 -2 -2V5a2 2 0 0 1 2 -2h4") }
    val eye by lazy {
        icon(
            "M2.062 12.348a1 1 0 0 1 0 -0.696a10.75 10.75 0 0 1 19.876 0a1 1 0 0 1 0 0.696a10.75 10.75 0 0 1 -19.876 0",
            "M15 12a3 3 0 1 1 -6 0a3 3 0 1 1 6 0",
        )
    }
    val eyeOff by lazy {
        icon(
            "M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575a1 1 0 0 1 0 0.696a10.747 10.747 0 0 1 -1.444 2.49",
            "M14.084 14.158a3 3 0 0 1 -4.242 -4.242",
            "M17.479 17.499a10.75 10.75 0 0 1 -15.417 -5.151a1 1 0 0 1 0 -0.696a10.75 10.75 0 0 1 4.446 -5.143",
            "M2 2l20 20",
        )
    }

    private fun icon(vararg paths: String): ImageVector =
        ImageVector.Builder(defaultWidth = 24.dp, defaultHeight = 24.dp, viewportWidth = 24f, viewportHeight = 24f).apply {
            for (path in paths) {
                addPath(
                    PathParser().parsePathString(path).toNodes(),
                    stroke = SolidColor(Color.Black),
                    strokeLineWidth = 2f,
                    strokeLineCap = StrokeCap.Round,
                    strokeLineJoin = StrokeJoin.Round,
                )
            }
        }.build()
}
