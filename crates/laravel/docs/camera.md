# Camera and Photos

## Introduction

Most apps need a photo sooner or later: a receipt, a profile picture, a damaged parcel. The `camera` plugin opens the phone's camera or its photo library from your Inertia pages, and hands each photo back as an ordinary JavaScript `File`. You upload it with an Inertia form, and your Laravel Rust handler stores it like any other upload.

> **Caution**
>
> The camera plugin is in alpha. Its options may change before it is stable, so try it in a test app first.

## Installing the Plugin

To get started, enable the plugin in the `plugins` section of your `lairport.toml` file. If you would like to take photos, also tell your users why the app needs the camera:

```toml title="lairport.toml"
[plugins]
camera = true

[permissions]
camera = "Take photos of your receipts."
```

The next time you run `lairport sync`, or `dev` or `build`, the plugin is added to your app. Picking from the photo library doesn't need a permission at all, since the system's picker runs outside your app and only hands over what your user picks. If your app only picks from the photo library, you may leave the `camera` permission out. If it saves to the photo library, iOS asks your user first, so add a `save_photos` reason too, as described in [Saving to the Photo Library](#saving-to-the-photo-library). Running `lairport install camera` adds both reasons for you to reword.

## Taking a Photo

The `takePhoto` method opens the camera. It resolves the photo as a `File`, or `null` when your user cancels. When they don't allow the camera, it throws a `CameraError`, as [Handling Errors](#handling-errors) explains. Since the result is a `File`, it goes straight into an Inertia form:

```tsx title="resources/js/pages/Receipts/Create.tsx"
import { useForm } from '@inertiajs/react';
import { native } from '@lairport/core';

export default function Create() {
    const form = useForm<{ merchant: string; photo: File | null }>({ merchant: '', photo: null });

    async function takePhoto() {
        const photo = await native.camera.takePhoto({ maxSize: 2000 });

        if (photo) form.setData('photo', photo);
    }

    return (
        <form onSubmit={(event) => { event.preventDefault(); form.post('/receipts'); }}>
            <input value={form.data.merchant} onChange={(event) => form.setData('merchant', event.target.value)} />

            <button type="button" onClick={takePhoto}>Take a photo</button>
            {form.data.photo && <img src={URL.createObjectURL(form.data.photo)} alt="The receipt" />}
            {form.errors.photo && <p>{form.errors.photo}</p>}

            <button disabled={form.processing}>Save receipt</button>
        </form>
    );
}
```

Inertia sends a form that holds a `File` as `multipart/form-data`, so your handler receives the photo as an `UploadedFile`, validates it, and stores it:

```rust title="src/http/handlers/receipts.rs"
#[laravel::input]
pub struct StoreReceipt {
    #[validate(required, max_length(100))]
    merchant: String,
    #[validate(image, max_kilobytes(10240))]
    photo: Option<UploadedFile>,
}

pub async fn store(user: Authenticated<User>, Valid(form): Valid<StoreReceipt>) -> laravel::Result<Redirect> {
    let photo_path = match form.photo {
        Some(photo) => Some(photo.store("receipts").disk("local").await?),
        None => None,
    };

    create!(Receipt { user_id: user.id, merchant: &form.merchant, photo_path }).await?;

    Ok(redirect!(index).with("status", "Receipt saved."))
}
```

Phone cameras take large photos, often 4 to 12 MB. If you would like to upload a smaller one, you may pass the `maxSize` option, the longest side in pixels. The photo is scaled down and saved as a JPEG, turned the right way up, and without its location or other metadata. Without `maxSize`, the photo keeps its full size. On Android, it is then the camera's own file, with its metadata but [without its location](#keeping-the-location).

The `quality` option sets the JPEG quality, from `0` to `1`, whenever the photo is saved as a new JPEG. It defaults to `0.8` with `maxSize`, and to `1` without it.

If you would like the camera to open facing your user, as for a profile picture, you may pass `camera: 'front'`. iOS always honors it; on Android, it is a hint that most camera apps follow:

```js
const selfie = await native.camera.takePhoto({ camera: 'front', maxSize: 1024 });
```

## Recording a Video

The `recordVideo` method opens the camera to record a video, and resolves it as a `File`, or `null` when your user cancels. If you would like to limit its length, you may pass the `maxDuration` option, in seconds:

```js
const video = await native.camera.recordVideo({ maxDuration: 30 });
```

On iOS, recording a video records sound too, so the camera also needs a `microphone` permission:

```toml title="lairport.toml"
[permissions]
camera = "Record a video of the damage."
microphone = "Record the sound with your video."
```

### Uploading a Long Video

A `File` holds the whole video in memory, so a long one can crash your page. For a video that goes into a form as a `File`, set a `maxDuration`. For anything longer, pass `as: 'path'`. The video then stays on the phone, and you get its `path`, `name`, `type`, and `size` instead.

Pass the `path` to `native.files.upload`, which needs `transfer = true` under `[plugins]`. The app sends the file as the request's body, without a form or a session cookie, so it needs a temporary upload URL. [Uploading Files From the Device](/files/#uploading-files-from-the-device) shows the handler that makes one with `storage::temporary_upload_url`:

```js
const video = await native.camera.recordVideo({ as: 'path' });

if (video) {
    const { url, method, headers } = await fetch('/videos/upload-url').then((response) => response.json());

    await native.files.upload(url, video.path, { method, headers, onProgress });
}
```

The file is in your app's cache, and your app deletes it the next time it starts. The phone may delete it sooner when it is low on space. So upload it, or [save it to the photo library](#saving-to-the-photo-library), right away.

The `takePhoto`, `gallery.pickOne`, and `gallery.pick` methods take `as: 'path'` too, which helps when your user picks many photos or a video.

A browser, the desktop app, and apps built before Lairport 0.14 can't give a path, so there `as: 'path'` throws an `UnsupportedError` before the camera opens. If your page runs in those too, ask for a short `File` instead:

```js
if (native.supports('camera')) {
    const video = await native.camera.recordVideo({ as: 'path' });

    if (video) await native.files.upload(url, video.path, { method, headers, onProgress });
} else {
    const video = await native.camera.recordVideo({ maxDuration: 30 });

    if (video) await native.files.upload('/videos', video, { field: 'video', onProgress });
}
```

## Restoring a Photo After Android Closes Your App

On Android, the camera is another app. A phone that is low on memory may close yours while your user takes the photo. When they come back, your app starts again and your page loads anew, so the `takePhoto` call is gone, and so is everything they typed.

To get the photo back, call `native.camera.restored` when your page loads. It resolves the photo or video once, with the options you passed to `takePhoto`, and `null` when there is none. Keep a draft of the form's other fields in `localStorage`, and read it back at the same time:

```tsx title="resources/js/pages/Receipts/Create.tsx"
import { useForm } from '@inertiajs/react';
import { native } from '@lairport/core';
import { useEffect } from 'react';

export default function Create() {
    const form = useForm<{ merchant: string; photo: File | null }>({ merchant: '', photo: null });

    useEffect(() => {
        const merchant = localStorage.getItem('receipt.merchant');
        if (merchant) form.setData('merchant', merchant);

        native.camera.restored().then((photo) => {
            if (photo) form.setData('photo', photo);
        });
    }, []);

    async function takePhoto() {
        localStorage.setItem('receipt.merchant', form.data.merchant);

        const photo = await native.camera.takePhoto({ maxSize: 2000 });
        if (photo) form.setData('photo', photo);
    }

    function save() {
        form.post('/receipts', { onSuccess: () => localStorage.removeItem('receipt.merchant') });
    }

    return (
        <form onSubmit={(event) => { event.preventDefault(); save(); }}>
            <input value={form.data.merchant} onChange={(event) => form.setData('merchant', event.target.value)} />

            <button type="button" onClick={takePhoto}>Take a photo</button>
            <button disabled={form.processing}>Save receipt</button>
        </form>
    );
}
```

The `as` option isn't remembered, so if your page records long videos, call `restored({ as: 'path' })`. On iOS, the camera opens inside your app, so `restored` always resolves `null`. It does the same in a browser, in the desktop app, and in apps built before Lairport 0.14, so you don't have to check first.

## Picking From the Photo Library

The `gallery.pickOne` method opens the phone's photo library and resolves the photo your user picks, or `null` when they cancel:

```js
const avatar = await native.gallery.pickOne({ maxSize: 1024 });
```

To let your user pick several, use the `pick` method instead. It resolves an array of files in the order your user picked them, or an empty array when they cancel. You may pass the `limit` option to cap how many they may pick. Android 10 and earlier don't have the system photo picker, so there your user may choose more, and you receive the first ones up to the limit:

```js
const photos = await native.gallery.pick({ limit: 5, maxSize: 2000 });

form.setData('photos', photos);
```

By default, the library shows only photos. If you would like videos instead, pass `type: 'video'`, or `type: 'any'` for both. The `maxSize` and `quality` options work on photos as they do in `takePhoto`, and leave videos as they are.

### HEIC Photos

A HEIC photo comes back as a JPEG on both phones, since most browsers and servers can't show HEIC. Without `maxSize`, it keeps its full size, at a `quality` of `1`.

Android 8.1 and earlier can't read HEIC. There, the photo is refused, unless you pass `keepLocation: true`, which gives you the original HEIC file.

### Keeping the Location

Photos often record where they were taken. So that your app doesn't upload your user's home address by accident, photos from the camera and the photo library lose their location by default. The rest of a photo's metadata stays, unless the photo is saved as a new JPEG, which has none. If your app needs the location, such as for a site survey, you may pass `keepLocation: true`:

```js
const photo = await native.gallery.pickOne({ keepLocation: true });
```

The option has nothing to keep when the photo is saved as a new JPEG, as with `maxSize` or from HEIC, nor for a photo from `takePhoto` on iOS. Android's photo picker may also remove the location before your app gets the photo.

A motion photo has a short video behind the picture, which can hold the location too. You get a JPEG of the picture without the video, unless you pass `keepLocation: true`.

Android refuses a photo that it can't take the location out of, such as a TIFF file with a location. It gives you that photo too when you pass `keepLocation: true`.

> **Caution**
>
> Videos keep their location, and so may photos that your users choose in a browser or in an app built before Lairport 0.14. If your server shows uploads to other people, remove the location there too.

### Photos That Can't Be Read

Sometimes one of the photos your user picks can't be read, such as a damaged file. The `pick` method then resolves the others. To tell your user which ones are missing, you may provide the `onFailed` option, which receives the `name` of each one, and a `message` that says why:

```js
const photos = await native.gallery.pick({
    onFailed: (failed) => setNotice(failed.map(({ message }) => message).join(' ')),
});
```

When none of them can be read, `pick` throws a `CameraError` with the code `unreadable` instead. The `pickOne` method does the same for its one photo.

## Saving to the Photo Library

The `gallery.save` method goes the other way: it puts a photo or video your page has into the phone's photo library, where your user finds it in the Photos or Gallery app. It takes a `File` or `Blob`, such as a photo from `takePhoto`, an image your page drew on a canvas, or a video your page fetched:

```js
const response = await fetch(`/receipts/${receipt.id}/photo`);
const saved = await native.gallery.save(await response.blob());

if (saved) {
    native.toast('Saved to Photos.');
}
```

It resolves where the photo went, as `{ id, name }`: on Android, `id` is the photo's `content://` address, and on iOS, its identifier in the photo library. On Android, the photo goes in an album named after your app. If your user doesn't allow the photo library, `save` throws a `CameraError` with the code `permissionDenied`.

For a large video, you may save the file `native.files.download` wrote instead, by its `path`. The file goes straight from the app's folder to the library, without passing through your page. In a browser, `path` is `null`, because the browser keeps the file in its own downloads:

```js
const video = await native.files.download(signedUrl);

if (video.path) {
    await native.gallery.save(video.path);
}
```

You may also pass what `as: 'path'` gave you, as in `native.gallery.save(video)`, which keeps the video's `name`.

A path must be in one of your app's own folders: the documents folder, where `download` saves on a phone, or `lairport-files`, where the camera, the microphone, and `native.files.write` keep theirs. Any other path is refused with the code `unreadable`. [Which Files Your Pages Can Reach](/files/#which-files-your-pages-can-reach) describes each folder.

You may save JPEG, PNG, GIF, WebP, HEIC, and AVIF photos, and MP4, MOV, M4V, 3GP, and WebM videos. The app looks at the file itself, not at its name, so a PDF named `photo.jpg` is refused with the code `unsupported`. So is an MP4 file that holds only sound, such as a voice recording. A `Blob` has no name, so it is saved as `photo` or `video` with its type's extension.

On iOS, saving asks your user for permission to add to their photo library, which never shows your app their other photos. Tell them why in your `lairport.toml` file:

```toml title="lairport.toml"
[permissions]
save_photos = "Save your receipts to Photos."
```

Android 10 and later need no permission at all. On Android 9 and earlier, the same `save_photos` key lets your app ask for storage, and the phone asks your user the first time your app saves.

## Running in a Browser

Your pages keep working in a browser. There, each method opens the browser's file chooser instead, which on a phone's browser offers the camera too. The `save` method downloads the file to the browser's downloads instead, and resolves with an `id` of `null`. The files come back as your user chose them, without `maxSize` scaling, and with any location they hold. The `as: 'path'` option throws an `UnsupportedError`. Browsers only open the file chooser in response to a tap, so call these methods from a button's click handler. The desktop app on macOS, Windows, and Linux works the same way.

## Handling Permissions

The first time your app opens the camera, the phone asks your user to allow it, showing your `camera` permission's text on iOS. If they don't allow it, `takePhoto` and `recordVideo` throw a `CameraError` with the code `permissionDenied`. iOS doesn't ask a second time, and Android stops asking once your user has said no twice. So offer to open your app's page in Settings, as [Opening Your App's Settings](/device/#opening-your-apps-settings) shows.

You don't have to ask before you open the camera. But if you would like to explain first why your app needs it, `native.camera.checkPermissions` tells you whether your user allows it, without asking them. The `requestPermissions` method asks without opening the camera. Both resolve `{ camera }`, which is `'granted'`, `'denied'`, or `'prompt'`:

```js
let { camera } = await native.camera.checkPermissions();

if (camera !== 'granted') {
    ({ camera } = await native.camera.requestPermissions());
}

if (camera === 'denied') {
    setNotice('Allow the camera in Settings to take photos.');
}
```

Ask even when `checkPermissions` gives `'denied'`, because Android may still show its question. When it doesn't, `requestPermissions` gives `'denied'` again. In a browser and the desktop app, both always give `'prompt'`. In an app built before Lairport 0.14, both throw an `UnsupportedError`.

Ask for one permission at a time. While Android shows another question, such as the microphone's, it doesn't show the camera's. Then `takePhoto` and `recordVideo` throw `permissionDenied` though your user was never asked, and `requestPermissions` gives the state unchanged, such as `'prompt'`. Ask again once your user has answered the other question.

## Handling Errors

The camera and the photo library resolve `null`, or an empty array from `pick`, only when your user cancels. Every refusal throws a `CameraError`, whose `code` says why and whose `message` is a sentence for you to read or log:

```js
import { CameraError, native } from '@lairport/core';

try {
    const photo = await native.camera.takePhoto({ maxSize: 2000 });

    if (photo) form.setData('photo', photo);
} catch (error) {
    if (!(error instanceof CameraError) || error.code !== 'permissionDenied') {
        throw error;
    }

    setNotice('Allow the camera in Settings to take a photo.');
}
```

The `code` is one of these:

| Code | Meaning |
| --- | --- |
| `busy` | The camera, the photo library, or another plugin's screen is already open, such as after a double tap. |
| `closed` | Your app's screen closed while the camera or the photo library was open. |
| `invalidOption` | An option is out of range: `maxSize`, `limit`, and `maxDuration` must be at least `1`, and `quality` from `0` to `1`. |
| `noReason` | Your `lairport.toml` file lacks a reason under `[permissions]`. The `message` says which line to add: `camera`, `microphone` to record a video on iOS, or `save_photos` to save on iOS and on Android 9 and earlier. |
| `permissionDenied` | Your user doesn't allow the camera, or saving to the photo library. |
| `unavailable` | The phone has no camera, or the camera or the photo library failed. |
| `unreadable` | The photo or video can't be read, or its path is outside your app's own folders. |
| `unsupported` | `gallery.save` got a file that is neither a photo nor a video. |

If the app lacks the `camera` plugin, each call but `restored` throws an `UnsupportedError` instead.

> **Note**
>
> Your new pages also run in the apps your users installed earlier. There, `takePhoto`, `recordVideo`, and `gallery.save` still resolve `null` when your user doesn't allow them, and other refusals are a `NativeError` without these codes. One photo that can't be read fails the whole `pick`, and `keepLocation` and `onFailed` are ignored.

## Next Steps

Read the [Native Plugins](/native-plugins/) guide to see the other features you can add to `lairport.toml`, and the [JavaScript Adapter](/js-adapter/) guide for the rest of `@lairport/core`. The [configuration](/configuration/#plugins) reference lists every plugin key.
