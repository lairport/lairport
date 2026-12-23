import { ErrorScreen } from '@/components/error-boundary';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    return <ErrorScreen title={error.message} description={`Error ${error.status}`} />;
}
